type ModifierValue = boolean | string | number | undefined | null
type Modifiers = Record<string, ModifierValue>

export interface BEM {
  (element?: string, modifiers?: Modifiers): string
  element(name: string): string
  is(modifier: string): string
}

function createBEM(prefixName: string): BEM {
  const block = (element?: string, modifiers: Modifiers = {}): string => {
    const base = element ? `${prefixName}__${element}` : prefixName
    const classes = [base]

    Object.entries(modifiers).forEach(([name, value]) => {
      if (value === undefined || value === null || value === false || value === '') return
      classes.push(value === true ? `${base}--${name}` : `${base}--${name}-${value}`)
    })

    return classes.join(' ')
  }

  return Object.assign(block, {
    element: (name: string) => `${prefixName}__${name}`,
    is: (modifier: string) => `${prefixName}--${modifier}`,
  })
}

export function createNamespace(name: string): BEM {
  return createBEM(`u-${name}`)
}
