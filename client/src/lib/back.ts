/**
 * Android Back (and the browser's Back) closes the topmost sheet instead of leaving the app.
 * Each open sheet pushes a history entry; a popstate closes only the top one. A sheet closed by
 * its own button drops its entry with history.back(), and the popstate that causes is swallowed.
 */
export interface BackEnv {
  push(): void;
  back(): void;
  listen(cb: () => void): void;
}

export function createBackStack(env: BackEnv) {
  const stack: { close: () => void }[] = [];
  let swallow = 0;
  env.listen(() => {
    if (swallow > 0) {
      swallow--;
      return;
    }
    stack.pop()?.close();
  });
  return {
    /** A sheet opened; `close` runs on Back. Returns the disposer for when it closes by hand. */
    push(close: () => void): () => void {
      const entry = { close };
      stack.push(entry);
      env.push();
      return () => {
        const i = stack.indexOf(entry);
        if (i < 0) return; // Back already took it
        stack.splice(i, 1);
        swallow++;
        env.back();
      };
    },
  };
}

let shared: ReturnType<typeof createBackStack> | null = null;

/** The page's back stack (window history). */
export function backStack() {
  shared ??= createBackStack({
    push: () => history.pushState({ sheet: true }, ''),
    back: () => history.back(),
    listen: (cb) => window.addEventListener('popstate', cb),
  });
  return shared;
}
