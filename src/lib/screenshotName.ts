/** The hint the backend turns into a file name (it cleans it again; the page never gives a path). */
export function screenshotHint(title: string, episode: number | null): string {
  return [title.trim(), episode === null ? '' : `Episode ${episode}`].filter(Boolean).join(' - ');
}

/** The base64 part of a PNG data URL, or null for anything else. */
export function base64Payload(dataUrl: string): string | null {
  const prefix = 'data:image/png;base64,';
  return dataUrl.startsWith(prefix) && dataUrl.length > prefix.length ? dataUrl.slice(prefix.length) : null;
}
