interface IconProps {
  className?: string
}

function base(className?: string) {
  return {
    className,
    fill: 'none',
    stroke: 'currentColor',
    strokeWidth: 1.8,
    strokeLinecap: 'round' as const,
    strokeLinejoin: 'round' as const,
    viewBox: '0 0 24 24',
  }
}

export function IconLock({ className }: IconProps) {
  return (
    <svg {...base(className)}>
      <rect x="4.5" y="10.5" width="15" height="9.5" rx="2.5" />
      <path d="M8 10.5V8a4 4 0 0 1 8 0v2.5" />
      <circle cx="12" cy="15" r="1.4" fill="currentColor" stroke="none" />
    </svg>
  )
}

export function IconFolder({ className }: IconProps) {
  return (
    <svg {...base(className)}>
      <path d="M3 7.5A2.5 2.5 0 0 1 5.5 5h3.4l2 2.4h7.6A2.5 2.5 0 0 1 21 9.9v6.6a2.5 2.5 0 0 1-2.5 2.5h-13A2.5 2.5 0 0 1 3 16.5z" />
    </svg>
  )
}

export function IconQueue({ className }: IconProps) {
  return (
    <svg {...base(className)}>
      <path d="M12 3v12m0 0-4-4m4 4 4-4" />
      <path d="M4 19h16" />
    </svg>
  )
}

export function IconShield({ className }: IconProps) {
  return (
    <svg {...base(className)}>
      <path d="M12 3 5 5.5v5.2c0 4.4 2.9 7.9 7 9.3 4.1-1.4 7-4.9 7-9.3V5.5z" />
      <path d="m9 11.5 2.1 2.1 4-4.2" />
    </svg>
  )
}

export function IconSearch({ className }: IconProps) {
  return (
    <svg {...base(className)}>
      <circle cx="11" cy="11" r="6.5" />
      <path d="m16 16 4 4" />
    </svg>
  )
}

export function IconX({ className }: IconProps) {
  return (
    <svg {...base(className)}>
      <path d="M6 6l12 12M18 6 6 18" />
    </svg>
  )
}

export function IconRefresh({ className }: IconProps) {
  return (
    <svg {...base(className)}>
      <path d="M20 12a8 8 0 1 1-2.6-6" />
      <path d="M20 3.5V9h-5.5" />
    </svg>
  )
}

export function IconUp({ className }: IconProps) {
  return (
    <svg {...base(className)}>
      <path d="M12 20V4m0 0-5.5 5.5M12 4l5.5 5.5" />
    </svg>
  )
}

export function IconInfo({ className }: IconProps) {
  return (
    <svg {...base(className)}>
      <circle cx="12" cy="12" r="8.5" />
      <path d="M12 11v5.5" />
      <circle cx="12" cy="7.8" r="1.1" fill="currentColor" stroke="none" />
    </svg>
  )
}

export function IconCopy({ className }: IconProps) {
  return (
    <svg {...base(className)}>
      <rect x="9" y="9" width="11" height="11" rx="2" />
      <path d="M5.5 15H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2v.5" />
    </svg>
  )
}

export function IconRun({ className }: IconProps) {
  return (
    <svg {...base(className)}>
      <path d="M5 4.5 19 12 5 19.5z" />
    </svg>
  )
}

export function IconUnlock({ className }: IconProps) {
  return (
    <svg {...base(className)}>
      <rect x="4.5" y="10.5" width="15" height="9.5" rx="2.5" />
      <path d="M8 10.5V8a4 4 0 0 1 7.7-1.6" />
      <circle cx="12" cy="15" r="1.4" fill="currentColor" stroke="none" />
    </svg>
  )
}

export function IconRename({ className }: IconProps) {
  return (
    <svg {...base(className)}>
      <path d="M4 20h4L19.5 8.5a2.1 2.1 0 0 0-3-3L5 17z" />
      <path d="m13.5 6.5 3 3" />
    </svg>
  )
}

export function IconTrash({ className }: IconProps) {
  return (
    <svg {...base(className)}>
      <path d="M4 7h16M9 7V5a1.5 1.5 0 0 1 1.5-1.5h3A1.5 1.5 0 0 1 15 5v2" />
      <path d="M6 7l1 12.5A1.5 1.5 0 0 0 8.5 21h7a1.5 1.5 0 0 0 1.5-1.5L18 7" />
    </svg>
  )
}

export function IconKey({ className }: IconProps) {
  return (
    <svg {...base(className)}>
      <circle cx="8" cy="15.5" r="4" />
      <path d="m11 12.5 8-8m-2.5 2.5L18 9m-2.5-2.5L17 8" />
    </svg>
  )
}

export function IconGhost({ className }: IconProps) {
  return (
    <svg {...base(className)}>
      <path d="M4 10.5C4 6.9 7.6 4 12 4s8 2.9 8 6.5c0 2.3-1.3 4-2.6 5.2l1 3.3-3.2-1.7a9 9 0 0 1-6.4 0l-3.2 1.7 1-3.3C5.3 14.5 4 12.8 4 10.5z" />
      <circle cx="9.5" cy="10.5" r="1.2" fill="currentColor" stroke="none" />
      <circle cx="14.5" cy="10.5" r="1.2" fill="currentColor" stroke="none" />
    </svg>
  )
}

export function IconTerminal({ className }: IconProps) {
  return (
    <svg {...base(className)}>
      <rect x="3" y="4.5" width="18" height="15" rx="2.5" />
      <path d="m7 9 3 3-3 3" />
      <path d="M12.5 15h4" />
    </svg>
  )
}

export function IconArrowLeft({ className }: IconProps) {
  return (
    <svg {...base(className)}>
      <path d="M19 12H5m0 0 5.5 5.5M5 12l5.5-5.5" />
    </svg>
  )
}

export function IconExternal({ className }: IconProps) {
  return (
    <svg {...base(className)}>
      <path d="M14 4h6v6" />
      <path d="M20 4 11 13" />
      <path d="M19 14v4a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2h4" />
    </svg>
  )
}

export function IconChevronDown({ className }: IconProps) {
  return (
    <svg {...base(className)}>
      <path d="m6 9 6 6 6-6" />
    </svg>
  )
}

export function IconTimer({ className }: IconProps) {
  return (
    <svg {...base(className)}>
      <circle cx="12" cy="13" r="7.5" />
      <path d="M12 13V9" />
      <path d="M9 2.5h6" />
    </svg>
  )
}
