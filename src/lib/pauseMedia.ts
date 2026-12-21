/** Pauses every playing `<video>` and `<audio>` under `root` (the page, when the app is sent to the background). */
export function pauseMedia(root: Pick<Document, 'querySelectorAll'>): number {
  let paused = 0;
  root.querySelectorAll<HTMLMediaElement>('video, audio').forEach((media) => {
    if (media.paused) return;
    media.pause();
    paused += 1;
  });
  return paused;
}
