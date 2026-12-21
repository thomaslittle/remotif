import { Icon } from './Icon';
import type { RemoteKey } from '../lib/types';

export function Dpad({
  onKey,
  size = 'compact',
  disabled = false,
}: {
  onKey: (key: RemoteKey) => void;
  size?: 'compact' | 'full';
  disabled?: boolean;
}) {
  const press = (key: RemoteKey) => {
    if (!disabled) onKey(key);
  };
  return (
    <div className={`dpad dpad-${size}`} role="group" aria-label="Direction pad">
      <span />
      <button type="button" className="dpad-key dpad-up" aria-label="Up" disabled={disabled} onClick={() => press('up')}>
        <Icon name="chevron" size={size === 'full' ? 26 : 22} className="rot-up" />
      </button>
      <span />
      <button type="button" className="dpad-key dpad-left" aria-label="Left" disabled={disabled} onClick={() => press('left')}>
        <Icon name="chevron" size={size === 'full' ? 26 : 22} className="rot-left" />
      </button>
      <button type="button" className="dpad-ok" aria-label="OK" disabled={disabled} onClick={() => press('ok')}>
        <span>OK</span>
      </button>
      <button type="button" className="dpad-key dpad-right" aria-label="Right" disabled={disabled} onClick={() => press('right')}>
        <Icon name="chevron" size={size === 'full' ? 26 : 22} className="rot-right" />
      </button>
      <span />
      <button type="button" className="dpad-key dpad-down" aria-label="Down" disabled={disabled} onClick={() => press('down')}>
        <Icon name="chevron" size={size === 'full' ? 26 : 22} className="rot-down" />
      </button>
      <span />
    </div>
  );
}

export function KeyButton({
  icon,
  label,
  onPress,
  disabled,
  wide = false,
  subtle = false,
}: {
  icon: React.ComponentProps<typeof Icon>['name'];
  label: string;
  onPress: () => void;
  disabled?: boolean;
  wide?: boolean;
  subtle?: boolean;
}) {
  return (
    <button
      type="button"
      className={`key-button ${wide ? 'is-wide' : ''} ${subtle ? 'is-subtle' : ''}`}
      aria-label={label}
      disabled={disabled}
      onClick={onPress}
    >
      <Icon name={icon} size={21} />
      {wide && <span>{label}</span>}
    </button>
  );
}
