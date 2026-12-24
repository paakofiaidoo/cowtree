export function Logo({ className }: { className?: string }) {
  return (
    <svg viewBox="0 0 240 240" className={className} aria-hidden="true">
      <rect width="240" height="240" rx="52" fill="#16181a" />
      <path d="M84 190V58M84 150c0-44 78-30 78-74" stroke="#f4f1ea" strokeWidth="18" strokeLinecap="round" fill="none" />
      <circle cx="84" cy="192" r="24" fill="#f4f1ea" />
      <circle cx="162" cy="70" r="26" fill="#f4f1ea" />
    </svg>
  )
}
