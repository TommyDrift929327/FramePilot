import type { ButtonHTMLAttributes, ReactNode } from 'react';

const VARIANTS = {
  primary:
    'bg-real text-night font-semibold shadow-[0_0_18px_rgb(118_185_0/0.35)] hover:brightness-110',
  secondary:
    'border border-line bg-raised text-ink hover:border-real/60 hover:text-real',
  ghost: 'text-muted hover:text-ink hover:bg-raised',
} as const;

export function Button({
  variant = 'secondary',
  className = '',
  ...props
}: ButtonHTMLAttributes<HTMLButtonElement> & { variant?: keyof typeof VARIANTS }) {
  return (
    <button
      type="button"
      className={`rounded-lg px-3.5 py-2 text-sm transition disabled:opacity-40 ${VARIANTS[variant]} ${className}`}
      {...props}
    />
  );
}

export function Notice({ tone, children }: { tone: 'warn' | 'bad'; children: ReactNode }) {
  const color = tone === 'bad' ? 'border-bad text-bad' : 'border-gen text-gen';
  return (
    <p className={`selectable rounded-lg border border-l-4 bg-panel/70 py-2 pl-3 text-sm ${color}`}>
      {children}
    </p>
  );
}

/** Actionable card: a problem plus the concrete next step, with optional buttons. */
export function Solution({
  title,
  children,
  action,
}: {
  title: string;
  children: ReactNode;
  action?: ReactNode;
}) {
  return (
    <div className="rounded-xl border border-real/40 bg-real/10 p-4">
      <p className="font-display text-sm font-semibold text-real">{title}</p>
      <div className="selectable mt-1 text-sm">{children}</div>
      {action && <div className="mt-3 flex flex-wrap gap-2">{action}</div>}
    </div>
  );
}

export function formatDate(iso: string | null | undefined): string {
  if (!iso) return 'jamais';
  const date = new Date(iso);
  return Number.isNaN(date.getTime())
    ? iso
    : date.toLocaleString('fr-FR', { dateStyle: 'medium', timeStyle: 'short' });
}