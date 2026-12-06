/** Authored stroke icons, 16px grid, 1.5 stroke. */
export function ExternalIcon() {
  return (
    <svg className="icon" width="12" height="12" viewBox="0 0 16 16" aria-hidden="true" fill="none" stroke="currentColor" strokeWidth="1.5">
      <path d="M6 3H3v10h10v-3M9 3h4v4M13 3 7 9" />
    </svg>
  );
}

export function ChevronIcon() {
  return (
    <svg className="icon chev" width="12" height="12" viewBox="0 0 16 16" aria-hidden="true" fill="none" stroke="currentColor" strokeWidth="1.5">
      <path d="m6 3 5 5-5 5" />
    </svg>
  );
}

/** External link that opens HashScan in a new tab. */
export function Ext({ href, children, className }: { href: string; children: React.ReactNode; className?: string }) {
  return (
    <a className={'ext ' + (className ?? '')} href={href} target="_blank" rel="noreferrer noopener">
      <span>{children}</span>
      <ExternalIcon />
    </a>
  );
}
