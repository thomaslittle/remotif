import { Icon, type IconName } from './Icon';
import { Button } from './ui/button';

export function SkeletonRows({ count = 4 }: { count?: number }) {
  return (
    <div className="skeleton-list" aria-hidden="true">
      {Array.from({ length: count }).map((_, index) => (
        <div className="skeleton-row" key={index}>
          <span className="skeleton-avatar" />
          <span className="skeleton-lines">
            <span style={{ width: `${58 + ((index * 11) % 30)}%` }} />
            <span style={{ width: `${32 + ((index * 7) % 24)}%` }} />
          </span>
        </div>
      ))}
    </div>
  );
}

export function ErrorPanel({
  message,
  onRetry,
  label = 'Try again',
  title = 'That did not work',
}: {
  message: string;
  onRetry?: () => void;
  label?: string;
  title?: string;
}) {
  return (
    <div className="error-panel" role="alert">
      <h3>
        <Icon name="alert" size={18} />
        {title}
      </h3>
      <p>{message}</p>
      {onRetry && (
        <Button variant="secondary" type="button" onClick={onRetry}>
          <Icon name="refresh" size={16} />
          {label}
        </Button>
      )}
    </div>
  );
}

export function EmptyState({
  icon,
  title,
  body,
  action,
}: {
  icon: IconName;
  title: string;
  body: string;
  action?: React.ReactNode;
}) {
  return (
    <div className="empty-state">
      <h3>
        <Icon name={icon} size={20} />
        {title}
      </h3>
      <p>{body}</p>
      {action}
    </div>
  );
}

export function Spinner({ size = 18 }: { size?: number }) {
  return <span className="spinner" style={{ width: size, height: size }} aria-hidden="true" />;
}

export function JobProgress({ job }: { job: import('../lib/types').Job | null }) {
  if (!job) return null;
  return (
    <div className={`job-progress is-${job.state}`}>
      <span className="job-icon">
        {job.state === 'running' ? (
          <Spinner size={20} />
        ) : job.state === 'error' ? (
          <Icon name="alert" size={20} />
        ) : (
          <Icon name="check" size={20} />
        )}
      </span>
      <div>
        <strong>
          {job.state === 'running'
            ? 'Working on your TV'
            : job.state === 'error'
              ? 'That did not finish'
              : 'Done'}
        </strong>
        <p>
          {job.error ??
            (job.state === 'running'
              ? job.message
              : job.message && job.message !== 'Done'
                ? job.message
                : 'Verified by the bridge.')}
        </p>
      </div>
    </div>
  );
}

