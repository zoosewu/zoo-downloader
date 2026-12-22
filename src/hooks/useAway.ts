// Whether the user is away from the computer (the backend watches keyboard and mouse input).
import { useEffect } from 'react';
import { atom, useAtomValue, useSetAtom } from 'jotai';
import { backend, type AwayStatus } from '../backend';

const awayAtom = atom<AwayStatus | null>(null);

/** Keep the status in sync with the backend. Mount once, at the app root. */
export function useAwaySync(ready: boolean) {
  const set = useSetAtom(awayAtom);
  useEffect(() => {
    if (!ready) return;
    let disposed = false;
    let unlisten: (() => void) | undefined;
    // Subscribe first, then load, so a change in between is not missed.
    backend.events.onAwayChanged(set).then((stop) => {
      if (disposed) return stop();
      unlisten = stop;
      backend.app
        .awayStatus()
        .then(set)
        .catch((error) => console.warn('[away] cannot load:', error.message));
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [ready, set]);
}

/** `null` until the backend answered. */
export function useAway() {
  return useAtomValue(awayAtom);
}
