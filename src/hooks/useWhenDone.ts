// What happens once every download is done. The backend owns it (the tray menu changes it too);
// this keeps one copy for the page.
import { useEffect } from 'react';
import { atom, useAtomValue, useSetAtom } from 'jotai';
import { backend, type WhenDoneStatus } from '../backend';

const whenDoneAtom = atom<WhenDoneStatus | null>(null);

/** Keep the status in sync with the backend. Mount once, at the app root. */
export function useWhenDoneSync(ready: boolean) {
  const set = useSetAtom(whenDoneAtom);
  useEffect(() => {
    if (!ready) return;
    let disposed = false;
    let unlisten: (() => void) | undefined;
    // Subscribe first, then load, so a change in between is not missed.
    backend.events.onWhenDoneChanged(set).then((stop) => {
      if (disposed) return stop();
      unlisten = stop;
      backend.whenDone
        .status()
        .then(set)
        .catch((error) => console.warn('[when done] cannot load:', error.message));
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [ready, set]);
}

/** `null` until the backend answered. */
export function useWhenDone() {
  return useAtomValue(whenDoneAtom);
}
