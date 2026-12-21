export function BrandMark({
  size = 30,
  wordmark = true,
}: {
  size?: number;
  wordmark?: boolean;
}) {
  return (
    <span className="brandmark" aria-label="Remotif">
      <img src="/icons/mark.svg" alt="" width={size} height={size} draggable={false} />
      {wordmark && <span className="brandmark-word">Remotif</span>}
    </span>
  );
}

export function BrandStamp() {
  return (
    <span className="brandstamp" aria-hidden="true">
      <img src="/icons/mark.svg" alt="" width={18} height={18} draggable={false} />
      <span>REMOTIF</span>
    </span>
  );
}
