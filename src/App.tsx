import { useCallback, useEffect, useState } from 'react';
import { api, onGamesUpdated, onStatus } from './api';
import type { GameInfo, GpuInfo } from './types';
import { GamePanel } from './ui/GamePanel';
import { Library } from './ui/Library';
import { SettingsPage } from './ui/SettingsPage';
import { Updates, useUpdateState } from './ui/Updates';

type View = 'games' | 'updates' | 'settings';
type Toast = { text: string; error: boolean };

function UpdateWindow() {
  const [update, setUpdate] = useUpdateState();
  return (
    <div className="flex h-full flex-col">
      <Updates state={update} onState={setUpdate} />
    </div>
  );
}

function MainApp() {
  const [view, setView] = useState<View>('games');
  const [games, setGames] = useState<GameInfo[]>([]);
  const [selectedId, setSelectedId] = useState('');
  const [gpu, setGpu] = useState<GpuInfo | null>(null);
  const [scanning, setScanning] = useState(false);
  const [toast, setToast] = useState<Toast | null>(null);
  const [update, setUpdate] = useUpdateState();

  const notify = useCallback((text: string, error = false) => setToast({ text, error }), []);
  const fail = useCallback((e: unknown) => notify(String(e), true), [notify]);
  const reload = useCallback(() => api.getGames().then(setGames).catch(fail), [fail]);

  useEffect(() => {
    void reload();
    void api.getGpu().then(setGpu).catch(fail);
    const listeners = Promise.all([
      onGamesUpdated(setGames),
      onStatus((s) => s.level !== 'info' && notify(s.message, s.level === 'error')),
    ]);
    return () => void listeners.then((stops) => stops.forEach((stop) => stop()));
  }, [reload, fail, notify]);

  useEffect(() => {
    if (!toast || toast.error) return;
    const timer = setTimeout(() => setToast(null), 4000);
    return () => clearTimeout(timer);
  }, [toast]);

  const scan = async () => {
    setScanning(true);
    try {
      setGames(await api.refreshGames());
    } catch (e) {
      fail(e);
    } finally {
      setScanning(false);
    }
  };

  const addFolder = async () => {
    try {
      const path = await api.pickGameFolder();
      if (!path) return;
      const added = await api.addGameFolder(path);
      await reload();
      setSelectedId(added.id);
    } catch (e) {
      fail(e);
    }
  };

  const game = games.find((g) => g.id === selectedId) ?? games[0];
  const tab = (id: View, text: string, dot = false) => (
    <button
      type="button"
      onClick={() => setView(id)}
      aria-current={view === id}
      className={`border-b-2 px-1 py-3 text-sm ${view === id ? 'border-real text-ink' : 'border-transparent text-muted hover:text-ink'}`}
    >
      {text}
      {dot && <span className="ml-1.5 inline-block size-2 rounded-full bg-gen" aria-label="nouvelle version" />}
    </button>
  );

  return (
    <div className="flex h-full flex-col">
      <nav className="flex items-center gap-6 border-b border-line px-5">
        <span className="mr-4 font-display text-xl">FramePilot</span>
        {tab('games', 'Jeux')}
        {tab('updates', 'Mises à jour', update?.status === 'available')}
        {tab('settings', 'Paramètres')}
        <span className="ml-auto truncate text-xs text-muted">
          {gpu ? `${gpu.name}${gpu.driver_version ? `, pilote ${gpu.driver_version}` : ''}` : 'Détection du GPU…'}
        </span>
      </nav>

      <main className="flex min-h-0 flex-1">
        {view === 'games' && (
          <>
            <Library games={games} selectedId={game?.id ?? ''} scanning={scanning} onSelect={setSelectedId} onScan={() => void scan()} onAddFolder={() => void addFolder()} />
            {game ? (
              <GamePanel key={game.id} game={game} onGamesChanged={reload} onNotify={notify} />
            ) : (
              <div className="grid flex-1 place-items-center p-8 text-sm text-muted">Lance une analyse ou ajoute le dossier d’un jeu.</div>
            )}
          </>
        )}
        {view === 'updates' && <Updates state={update} onState={setUpdate} />}
        {view === 'settings' && <SettingsPage />}
      </main>

      {toast && (
        <div role="status" className={`selectable fixed right-4 bottom-20 flex max-w-md gap-3 rounded-lg border bg-raised px-4 py-3 text-sm shadow-xl ${toast.error ? 'border-bad' : 'border-good'}`}>
          <span>{toast.text}</span>
          <button type="button" onClick={() => setToast(null)} className="text-muted" aria-label="Fermer">✕</button>
        </div>
      )}
    </div>
  );
}

export default function App() {
  return window.location.hash === '#/update' ? <UpdateWindow /> : <MainApp />;
}
