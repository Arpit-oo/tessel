/**
 * Keep the screen awake. Wake Lock needs a secure context; on plain LAN HTTP fall back to a
 * muted, looping, inline video (Android keeps the screen on while media plays). In the Tessel app
 * the native activity keeps the screen on, so this is a no-op there.
 */
import { isApp } from './host';

const TINY_WEBM = 'data:video/webm;base64,GkXfo59ChoEBQveBAULygQRC84EIQoKEd2VibUKHgQJChYECGFOAZwEAAAAAAAIEEU2bdLpNu4tTq4QVSalmU6yBoU27i1OrhBZUrmtTrIHYTbuMU6uEElTDZ1OsggElTbuMU6uEHFO7a1OsggHu7AEAAAAAAABZAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAVSalmsirXsYMPQkBNgI1MYXZmNjIuMTIuMTAwV0GNTGF2ZjYyLjEyLjEwMESJiECfQAAAAAAAFlSua8iuAQAAAAAAAD/XgQFzxYi7G13jmGV7qJyBACK1nIN1bmSIgQCGhVZfVlA4g4EBI+ODhDuaygDgkLCBELqBEJqBAlWwhFW5gQESVMNn/HNzoGPAgGfImkWjh0VOQ09ERVJEh41MYXZmNjIuMTIuMTAwc3PWY8CLY8WIuxtd45hle6hnyKFFo4dFTkNPREVSRIeUTGF2YzYyLjI4LjEwMCBsaWJ2cHhnyKFFo4hEVVJBVElPTkSHkzAwOjAwOjAyLjAwMDAwMDAwMAAfQ7Z1w+eBAKOjgQAAgBACAJ0BKhAAEAAARwiFhYiZhIgCAgAMDWAA/v+rUICjmYED6ACxAQABEBAAGAAwP/QMAAAA/v+rUIAcU7trkbuPs4EAt4r3gQHxggGm8IED';

export function keepAwake(): () => void {
  if (isApp()) return () => {};
  if (isSecureContext && 'wakeLock' in navigator) {
    let lock: WakeLockSentinel | null = null;
    const acquire = async () => {
      if (document.visibilityState !== 'visible') return;
      try { lock = await navigator.wakeLock.request('screen'); } catch { /* denied or hidden */ }
    };
    const onVis = () => { if (!lock || lock.released) void acquire(); };
    document.addEventListener('visibilitychange', onVis);
    void acquire();
    return () => {
      document.removeEventListener('visibilitychange', onVis);
      void lock?.release();
    };
  }

  const v = document.createElement('video');
  v.src = TINY_WEBM;
  v.muted = true;
  v.loop = true;
  v.playsInline = true;
  v.setAttribute('playsinline', '');
  v.setAttribute('aria-hidden', 'true');
  v.style.cssText = 'position:fixed;width:1px;height:1px;opacity:0;pointer-events:none;left:0;top:0';
  document.body.appendChild(v);
  const play = () => { void v.play().catch(() => {}); };
  // Autoplay may need a user gesture; retry on every touch until it plays.
  const onTouch = () => { if (v.paused) play(); };
  const onVis = () => { if (document.visibilityState === 'visible') play(); };
  document.addEventListener('pointerdown', onTouch, true);
  document.addEventListener('visibilitychange', onVis);
  play();
  return () => {
    document.removeEventListener('pointerdown', onTouch, true);
    document.removeEventListener('visibilitychange', onVis);
    v.pause();
    v.remove();
  };
}
