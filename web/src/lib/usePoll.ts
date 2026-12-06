/** Polls an async loader every POLL_MS and restarts when the key changes. */
import { useEffect, useRef, useState } from 'react';
import { POLL_MS } from '../config';

export interface Poll<T> {
  data?: T;
  error?: string;
  loading: boolean;
  at?: Date;
}

export function usePoll<T>(key: string, load: (signal: AbortSignal) => Promise<T>, ms = POLL_MS): Poll<T> {
  const [state, setState] = useState<Poll<T>>({ loading: true });
  const loadRef = useRef(load);
  loadRef.current = load;
  useEffect(() => {
    let alive = true;
    let ctl: AbortController | undefined;
    setState({ loading: true });
    const run = async () => {
      ctl?.abort();
      ctl = new AbortController();
      const signal = ctl.signal;
      try {
        const data = await loadRef.current(signal);
        if (alive) setState({ data, loading: false, at: new Date() });
      } catch (e) {
        if (alive && !signal.aborted) setState((s) => ({ ...s, loading: false, error: (e as Error).message || 'Request failed' }));
      }
    };
    run();
    const id = window.setInterval(() => {
      if (!document.hidden) run();
    }, ms);
    return () => {
      alive = false;
      window.clearInterval(id);
      ctl?.abort();
    };
  }, [key, ms]);
  return state;
}
