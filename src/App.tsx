import { useCallback, useEffect, useState } from 'react';
import { api, onStatus, onUpdateStatus } from './api';
import {
  FRAME_GEN_OPTIONS,
  UPSCALING_OPTIONS,
  type CompatibilityReport,
  type GameInfo,
  type GpuInfo,
  type Settings,
  type StatusMessage,
  type UpdateState,
} from './types';

function UpdateWindow() {
  const [state, setState] = useState<UpdateState | null>(null);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);

  useEffect(() => {
    void api.getUpdateStatus().then(setState).catch((e) => setMessage(String(e)));
    const unlisten = onUpdateStatus(setState);
    return () => {
      void unlisten.then((f) => f());
    };
  }, []);

  const install = async () => {
    setBusy(true);
    setMessage(null);
    try {
      const result = await api.installLatestUpdate();
      setMessage(result);
    } catch (e) {
      setMessage(String(e));
    } finally {
      setBusy(false);
    }
  };

  const release = state?.release;
  return (
    <div className="flex h-full flex-col bg-slate-950 text-slate-100">
      <header className="border-b border-slate-800 px-6 py-4">
        <h1 className="text-lg font-semibold">Mise à jour FramePilot</h1>
        <p className="text-sm text-slate-400">Version installée : {state?.current_version ?? '…'}</p>
      </header>
      <main className="flex-1 overflow-auto px-6 py-4">
        {release ? (
          <>
            <h2 className="text-xl font-semibold">{release.name}</h2>
            <p className="mt-1 text-sm text-sky-400">Version {release.version}</p>
            {release.published_at && (
              <p className="text-xs text-slate-500">Publiée le {release.published_at}</p>
            )}
            <pre className="mt-4 whitespace-pre-wrap font-sans text-sm leading-relaxed text-slate-200">
              {release.body || 'Aucune description fournie dans la release GitHub.'}
            </pre>
          </>
        ) : (
          <p className="text-sm text-slate-400">
            {state?.status === 'up_to_date'
              ? 'FramePilot est à jour.'
              : state?.message ?? 'Aucune mise à jour disponible.'}
          </p>
        )}
        {message && <p className="mt-4 text-sm text-amber-300">{message}</p>}
      </main>
      <footer className="flex justify-end border-t border-slate-800 px-6 py-4">
        <button
          type="button"
          disabled={!release || busy}
          onClick={install}
          className="rounded bg-sky-600 px-5 py-2 text-sm font-medium text-white disabled:opacity-40"
        >
          {busy ? 'Installation…' : 'Installer'}
        </button>
      </footer>
    </div>
  );
}

function MainApp() {
  const [games, setGames] = useState<GameInfo[]>([]);
  const [selected, setSelected] = useState<string>('');
  const [gpu, setGpu] = useState<GpuInfo | null>(null);
  const [settings, setSettings] = useState<Settings | null>(null);
  const [compatibility, setCompatibility] = useState<CompatibilityReport | null>(null);
  const [upscaling, setUpscaling] = useState<string>('Disabled');
  const [frameGen, setFrameGen] = useState<string>('Off');
  const [status, setStatus] = useState<StatusMessage[]>([]);
  const [update, setUpdate] = useState<UpdateState | null>(null);
  const [busy, setBusy] = useState(false);

  const pushStatus = useCallback((msg: StatusMessage) => {
    setStatus((prev) => [msg, ...prev].slice(0, 12));
  }, []);

  const reload = useCallback(async () => {
    try {
      const [g, info, s, u] = await Promise.all([
        api.getGames(),
        api.getGpu(),
        api.getSettings(),
        api.getUpdateStatus(),
      ]);
      setGames(g);
      setGpu(info);
      setSettings(s);
      setUpdate(u);
      if (g.length && !selected) setSelected(g[0].id);
    } catch (e) {
      pushStatus({ level: 'error', message: String(e) });
    }
  }, [pushStatus, selected]);

  useEffect(() => {
    void reload();
    const listeners = Promise.all([onStatus(pushStatus), onUpdateStatus(setUpdate)]);
    return () => {
      void listeners.then((fns) => fns.forEach((f) => f()));
    };
  }, [pushStatus, reload]);

  useEffect(() => {
    if (!selected) return;
    void api
      .getCompatibility(selected)
      .then((report) => {
        setCompatibility(report);
        const game = games.find((g) => g.id === selected);
        setUpscaling(game?.applied?.upscaling ?? 'Disabled');
        setFrameGen(game?.applied?.frame_generation ?? 'Off');
      })
      .catch((e) => pushStatus({ level: 'error', message: String(e) }));
  }, [selected, games, pushStatus]);

  const game = games.find((g) => g.id === selected);

  const doRefresh = async () => {
    setBusy(true);
    try {
      setGames(await api.refreshGames());
    } catch (e) {
      pushStatus({ level: 'error', message: String(e) });
    } finally {
      setBusy(false);
    }
  };

  const doAddFolder = async () => {
    const path = await api.pickGameFolder();
    if (!path) return;
    try {
      const added = await api.addGameFolder(path);
      setGames(await api.refreshGames());
      setSelected(added.id);
    } catch (e) {
      pushStatus({ level: 'error', message: String(e) });
    }
  };

  const doApply = async () => {
    if (!selected) return;
    setBusy(true);
    try {
      await api.applyGameSettings(selected, upscaling, frameGen);
      setGames(await api.getGames());
      pushStatus({ level: 'info', message: 'Modifications appliquées' });
    } catch (e) {
      pushStatus({ level: 'error', message: String(e) });
    } finally {
      setBusy(false);
    }
  };

  const doRestore = async () => {
    if (!selected) return;
    setBusy(true);
    try {
      await api.restoreGameFiles(selected);
      setGames(await api.getGames());
      pushStatus({ level: 'info', message: 'Fichiers originaux restaurés' });
    } catch (e) {
      pushStatus({ level: 'error', message: String(e) });
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="min-h-full bg-slate-950 p-6 text-slate-100">
      <div className="mb-4 flex items-center justify-between">
        <h1 className="text-xl font-semibold">FramePilot 0.1.0</h1>
        <div className="flex items-center gap-2 text-sm">
          <span className="text-slate-400">
            {update?.status === 'available' ? `Mise à jour ${update.release?.version} disponible` : 'À jour'}
          </span>
          <button
            type="button"
            onClick={() => void api.checkUpdatesNow(true)}
            className="rounded border border-slate-700 px-2 py-1"
          >
            Vérifier
          </button>
          {update?.release && (
            <button
              type="button"
              onClick={() => void api.openUpdateWindow()}
              className="rounded border border-sky-600 px-2 py-1 text-sky-300"
            >
              Release
            </button>
          )}
        </div>
      </div>

      <p className="mb-4 text-sm text-slate-400">
        GPU : {gpu ? `${gpu.name} (${gpu.driver_version})` : 'détection…'}
      </p>

      <div className="grid grid-cols-[260px_1fr] gap-4">
        <div className="rounded border border-slate-800 p-3">
          <div className="mb-2 flex gap-2">
            <button
              type="button"
              disabled={busy}
              onClick={() => void doRefresh()}
              className="flex-1 rounded bg-slate-800 py-1 text-xs"
            >
              Détecter
            </button>
            <button
              type="button"
              onClick={() => void doAddFolder()}
              className="flex-1 rounded bg-slate-800 py-1 text-xs"
            >
              + Dossier
            </button>
          </div>
          <ul className="max-h-[430px] space-y-1 overflow-auto text-sm">
            {games.map((g) => (
              <li key={g.id}>
                <button
                  type="button"
                  onClick={() => setSelected(g.id)}
                  className={`w-full rounded px-2 py-1 text-left ${
                    g.id === selected ? 'bg-sky-700' : 'hover:bg-slate-800'
                  }`}
                >
                  <span className="block truncate">{g.name}</span>
                  <span className="text-xs text-slate-400">
                    {g.source} · {g.applied ? `${g.applied.upscaling} / ${g.applied.frame_generation}` : 'non modifié'}
                  </span>
                </button>
              </li>
            ))}
            {!games.length && <li className="text-slate-500">Aucun jeu détecté</li>}
          </ul>
        </div>

        <div className="rounded border border-slate-800 p-4">
          {game ? (
            <>
              <h2 className="text-lg font-semibold">{game.name}</h2>
              <p className="break-all text-xs text-slate-500">{game.path}</p>
              <p className="mt-1 text-xs text-slate-400">
                API : {game.api ?? 'inconnue'} · DLL : {game.detected_files.length}
              </p>
              {game.issues.map((issue) => (
                <p key={issue} className="mt-1 text-xs text-amber-300">
                  {issue}
                </p>
              ))}

              <div className="mt-4 grid grid-cols-2 gap-4">
                <div>
                  <h3 className="mb-2 text-sm font-semibold">Upscaling</h3>
                  {UPSCALING_OPTIONS.map((opt) => {
                    const s = compatibility?.upscaling[opt];
                    return (
                      <label key={opt} className="mb-1 block text-sm">
                        <input
                          type="radio"
                          name="upscaling"
                          checked={upscaling === opt}
                          disabled={!s?.available}
                          onChange={() => setUpscaling(opt)}
                        />{' '}
                        <span className={s?.available ? '' : 'text-slate-500'}>{opt}</span>
                        {s && !s.available && (
                          <span className="block pl-5 text-xs text-slate-500">{s.reason}</span>
                        )}
                      </label>
                    );
                  })}
                </div>
                <div>
                  <h3 className="mb-2 text-sm font-semibold">Frame Generation</h3>
                  {FRAME_GEN_OPTIONS.map((opt) => {
                    const s = compatibility?.frame_generation[opt];
                    return (
                      <label key={opt} className="mb-1 block text-sm">
                        <input
                          type="radio"
                          name="fg"
                          checked={frameGen === opt}
                          disabled={!s?.available}
                          onChange={() => setFrameGen(opt)}
                        />{' '}
                        <span className={s?.available ? '' : 'text-slate-500'}>{opt}</span>
                        {s && !s.available && (
                          <span className="block pl-5 text-xs text-slate-500">{s.reason}</span>
                        )}
                      </label>
                    );
                  })}
                </div>
              </div>

              <div className="mt-5 flex gap-2">
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => void doApply()}
                  className="rounded bg-sky-600 px-4 py-2 text-sm font-medium disabled:opacity-40"
                >
                  Appliquer
                </button>
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => void doRestore()}
                  className="rounded border border-slate-600 px-4 py-2 text-sm"
                >
                  Restaurer les fichiers originaux
                </button>
              </div>
              {compatibility?.warnings.map((w) => (
                <p key={w} className="mt-3 text-xs text-amber-300">
                  {w}
                </p>
              ))}
            </>
          ) : (
            <p className="text-sm text-slate-400">Sélectionnez un jeu.</p>
          )}
        </div>
      </div>

      <div className="mt-4 rounded border border-slate-800 p-3 text-xs">
        <p className="mb-1 font-semibold text-slate-300">Statut</p>
        {status.map((s, i) => (
          <p key={i} className={s.level === 'error' ? 'text-red-400' : s.level === 'warning' ? 'text-amber-300' : 'text-slate-400'}>
            {s.message}
          </p>
        ))}
        {settings && (
          <p className="mt-2 text-slate-500">
            Dépôt : {settings.github_repo} · Démarrage auto : {settings.autostart ? 'oui' : 'non'}
          </p>
        )}
      </div>
    </div>
  );
}

export default function App() {
  return window.location.hash === '#/update' ? <UpdateWindow /> : <MainApp />;
}
