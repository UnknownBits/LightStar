-- 0007: 审计日志查看权限与查询索引。
--
-- 只读查询入口 `GET /api/admin/audit-logs` 需要 `audit:read`；
-- 授予 admin，super 按角色层级自动继承；其他角色可通过个人 allow 获得。

INSERT INTO permission_catalog (permission, description) VALUES
    ('audit:read', '查看安全审计日志')
ON CONFLICT (permission) DO NOTHING;

INSERT INTO role_permissions (role, permission) VALUES
    ('admin', 'audit:read')
ON CONFLICT (role, permission) DO NOTHING;

CREATE INDEX IF NOT EXISTS audit_logs_event_id_idx
    ON audit_logs (event, id DESC);
CREATE INDEX IF NOT EXISTS audit_logs_actor_id_idx
    ON audit_logs (actor_id, id DESC);
CREATE INDEX IF NOT EXISTS audit_logs_target_id_idx
    ON audit_logs (target_id, id DESC);
