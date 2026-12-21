/**
 * The approved Motif agent mark. Amber is part of the mark itself, so it keeps
 * its brand colour in every context; the box is sized by height and the width
 * follows the 460×496 viewBox.
 */
export function MotifMark({
  size = 20,
  className,
}: {
  size?: number;
  className?: string;
}) {
  const width = Math.round((size * 460) / 496);
  return (
    <svg
      className={className}
      width={width}
      height={size}
      viewBox="0 0 460 496"
      fill="#EBA31A"
      aria-hidden="true"
      focusable="false"
    >
      <path d="M1 146V70C1 31.3 32.3 0 71 0 C83.5 0 95.6 3.4 106.4 9.7L333 140.8 C347 149 356 162.9 356 178.5 C356 199.8 338.5 217 317 217H271 C267.7 177 235.5 146 195.4 146Z" />
      <path d="M37 239H148C163 239 175 250 175 265 C175 292 140 306 84 312L186 437L103 485 C92.4 491.1 80.4 494.3 68.1 494.3 C31.1 494.3 1 464.2 1 427.2V275 C1 255.1 17.1 239 37 239Z" />
      <path d="M270 247H320C341 247 358 264 358 285 C358 304 349 322 333 332L242 388L181 322 C227 313 260 289 270 247Z" />
      <circle cx="410" cy="232" r="48" />
    </svg>
  );
}
