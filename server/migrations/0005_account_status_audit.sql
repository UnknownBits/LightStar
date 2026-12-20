-- 账户状态变更审计。
--
-- 状态可能由应用层修改（邮箱验证、换邮箱），也可能由运维直接在数据库中
-- 修改（例如禁用违规账户）。后一种路径绕过了所有 Rust 代码，只有数据库
-- 触发器能覆盖，因此在这里统一记录 active / unverified / disabled 的迁移。
--
-- 应用层在同一个事务里通过 set_config('lightstar.actor_id', ...) 传入操作者，
-- 并通过 set_config('lightstar.audit_source', 'app') 标记来源；直接执行 SQL
-- 时 actor_id 为 NULL，source 记为 'database'。
--
-- 审计是旁路能力：触发器内部吞掉写入异常并只发 WARNING，
-- 不能因为审计表故障而让账户状态变更失败。

CREATE OR REPLACE FUNCTION audit_account_status_change()
RETURNS trigger AS $$
DECLARE
    actor TEXT := NULLIF(current_setting('lightstar.actor_id', true), '');
    source TEXT := COALESCE(NULLIF(current_setting('lightstar.audit_source', true), ''), 'database');
BEGIN
    BEGIN
        INSERT INTO audit_logs (actor_id, event, target_id, detail)
        VALUES (
            actor,
            'account_status_changed',
            NEW.id::text,
            jsonb_build_object(
                'from', OLD.status,
                'to', NEW.status,
                'source', source
            )
        );
    EXCEPTION WHEN OTHERS THEN
        RAISE WARNING 'account status audit failed for %: %', NEW.id, SQLERRM;
    END;
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

DROP TRIGGER IF EXISTS app_users_status_audit ON app_users;

CREATE TRIGGER app_users_status_audit
    AFTER UPDATE OF status ON app_users
    FOR EACH ROW
    WHEN (OLD.status IS DISTINCT FROM NEW.status)
    EXECUTE FUNCTION audit_account_status_change();
