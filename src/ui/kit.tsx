import type { ButtonHTMLAttributes, ReactNode } from 'react';

const VARIANTS = {
  primary: 'bg-real text-night font-semibold hover:brightness-110',
  secondary: 'bg-raised text-ink hover:brightness-125',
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
      className={`rounded-md px-3.5 py-2 text-sm transition disabled:opacity-40 ${VARIANTS[variant]} ${className}`}
      {...props}
    />
  );
}

export function Notice({ tone, children }: { tone: 'warn' | 'bad'; children: ReactNode }) {
  const color = tone === 'bad' ? 'border-bad text-bad' : 'border-gen text-gen';
  return <p className={`selectable border-l-2 py-1 pl-3 text-sm ${color}`}>{children}</p>;
}

export function formatDate(iso: string | null | undefined): string {
  if (!iso) return 'jamais';
  const date = new Date(iso);
  return Number.isNaN(date.getTime())
    ? iso
    : date.toLocaleString('fr-FR', { dateStyle: 'medium', timeStyle: 'short' });
}
