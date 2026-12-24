import { useState } from 'react';
import type { GameInfo } from '../types';
import { Button } from './kit';

interface Props {
  games: GameInfo[];
  selectedId: string;
  scanning: boolean;
  onSelect: (id: string) => void;
  onScan: () => void;
  onAddFolder: () => void;
}

export function Library({ games, selectedId, scanning, onSelect, onScan, onAddFolder }: Props) {
  const [query, setQuery] = useState('');
  const shown = games.filter((g) => g.name.toLowerCase().includes(query.trim().toLowerCase()));

  return (
    <aside className="flex w-80 shrink-0 flex-col border-r border-line bg-panel/40">
      <div className="p-3">
        <input
          type="search"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder={`Chercher parmi ${games.length} jeu${games.length > 1 ? 'x' : ''}`}
          aria-label="Chercher un jeu"
          className="w-full rounded-lg border border-line bg-night px-3 py-2 text-sm placeholder:text-muted focus:border-real focus:outline-none"
        />
      </div>

      <ul className="min-h-0 flex-1 space-y-1 overflow-auto px-2 pb-2">
        {shown.map((game) => {
          const active = game.id === selectedId;
          const blocked = game.issues.some((i) => i.includes('Anti-triche'));
          return (
            <li key={game.id}>
              <button
                type="button"
                onClick={() => onSelect(game.id)}
                aria-current={active}
                className={`flex w-full items-center gap-3 rounded-lg border px-2.5 py-2.5 text-left transition ${
                  active
                    ? 'border-real/40 bg-raised shadow-[0_0_14px_rgb(118_185_0/0.15)]'
                    : 'border-transparent hover:border-line hover:bg-panel'
                }`}
              >
                <span
                  className={`grid size-9 shrink-0 place-items-center rounded-lg font-display text-lg ring-1 ring-line ${
                    active ? 'bg-real/15 text-real' : 'bg-panel text-muted'
                  }`}
                >
                  {game.name.charAt(0).toUpperCase()}
                </span>
                <span className="min-w-0">
                  <span className="block truncate text-sm font-medium">{game.name}</span>
                  <span
                    className={`block truncate text-xs ${
                      blocked ? 'text-bad' : game.applied ? 'text-gen' : 'text-muted'
                    }`}
                  >
                    {blocked
                      ? 'Protégé par anti-triche'
                      : game.applied
                        ? `${game.applied.upscaling}, ${game.applied.frame_generation === 'Off' ? 'sans frame gen' : game.applied.frame_generation}`
                        : game.source}
                  </span>
                </span>
              </button>
            </li>
          );
        })}
        {!shown.length && (
          <li className="p-3 text-sm text-muted">
            {scanning
              ? 'Recherche des jeux…'
              : games.length
                ? 'Aucun jeu à ce nom.'
                : 'Aucun jeu détecté. Ajoute un dossier ci-dessous.'}
          </li>
        )}
      </ul>

      <div className="flex gap-2 border-t border-line p-3">
        <Button className="flex-1" disabled={scanning} onClick={onScan}>
          {scanning ? 'Analyse…' : 'Analyser'}
        </Button>
        <Button
          className="flex-1"
          variant={games.length ? 'secondary' : 'primary'}
          onClick={onAddFolder}
        >
          Ajouter un dossier
        </Button>
      </div>
    </aside>
  );
}