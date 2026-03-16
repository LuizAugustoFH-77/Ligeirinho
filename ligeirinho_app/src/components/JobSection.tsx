import type { ReactNode } from 'react';

interface JobSectionProps {
  title: string;
  count: number;
  tone?: 'neutral' | 'warning' | 'danger' | 'success';
  actions?: ReactNode;
  children: ReactNode;
}

export function JobSection({ title, count, tone = 'neutral', actions, children }: JobSectionProps) {
  return (
    <section className={`job-section tone-${tone}`}>
      <header className="job-section-header">
        <div>
          <h2>{title}</h2>
          <span>{count} item{count !== 1 ? 's' : ''}</span>
        </div>
        {actions}
      </header>
      <div className="job-section-body">{children}</div>
    </section>
  );
}
