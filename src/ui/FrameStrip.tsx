/** Visualises the chosen multiplier: each rendered frame is followed by (n - 1) generated ones. */
export function FrameStrip({ multiplier }: { multiplier: string }) {
  const n = multiplier === 'Off' ? 1 : Number(multiplier.slice(1));
  const slots = 24;

  return (
    <figure>
      <div className="flex h-14 gap-1" aria-hidden="true">
        {Array.from({ length: slots }, (_, i) => (
          <div
            key={i}
            className={`flex-1 rounded-sm transition-colors duration-200 ${
              i % n === 0 ? 'bg-real' : 'border border-gen/70 bg-gen/20'
            }`}
          />
        ))}
      </div>
      <figcaption className="mt-2 flex flex-wrap gap-x-5 text-xs text-muted">
        <span><i className="mr-1.5 inline-block size-2 rounded-xs bg-real" />Image calculée par le jeu</span>
        {n > 1 && (
          <span>
            <i className="mr-1.5 inline-block size-2 rounded-xs border border-gen bg-gen/30" />
            {n - 1} image{n > 2 ? 's' : ''} générée{n > 2 ? 's' : ''} entre deux
          </span>
        )}
      </figcaption>
    </figure>
  );
}
