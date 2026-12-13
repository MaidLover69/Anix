import type { PluginInfo, PluginRegions, PluginSubtitles } from '../types';

/**
 * Settings › Plugins filters: language tabs, the "Works in" country, the per-card region line and
 * the subtitle-kind groups. Pure (only `Intl`), so `scripts/plugin-filters-test.mjs` can check it.
 */

type Languages = Pick<PluginInfo, 'sub_languages' | 'dub_languages'>;

/**
 * The languages any plugin serves (sub or dub), one tab each: the user's preferred languages first
 * in their order, then the rest by `nameOf` in `locale`.
 */
export function languageTabs(
  plugins: Languages[],
  preferred: string[],
  nameOf: (code: string) => string,
  locale: string
): string[] {
  const served = new Set(plugins.flatMap((p) => [...(p.sub_languages ?? []), ...(p.dub_languages ?? [])]));
  const first = [...new Set(preferred)].filter((code) => served.has(code));
  const rest = [...served]
    .filter((code) => !first.includes(code))
    .sort((a, b) => nameOf(a).localeCompare(nameOf(b), locale));
  return [...first, ...rest];
}

/** The plugin serves `code` as a sub or a dub; `null` (the All tab) takes every plugin. */
export function servesLanguage(plugin: Languages, code: string | null): boolean {
  return code === null || (plugin.sub_languages ?? []).includes(code) || (plugin.dub_languages ?? []).includes(code);
}

/** Shown for `country` (null = any): regions not known, `only` names it, or `except` does not. */
export function worksIn(plugin: { regions?: PluginRegions | null }, country: string | null): boolean {
  const regions = plugin.regions;
  if (!country || !regions) return true;
  return 'only' in regions ? regions.only.includes(country) : !regions.except.includes(country);
}

// The project's TS lib (ES2020) predates Intl.ListFormat, which WebKitGTK and Node both have.
const ListFormat = (
  Intl as unknown as { ListFormat: new (locale: string, options: object) => { format(items: string[]): string } }
).ListFormat;

const regionNames = new Map<string, Intl.DisplayNames | null>();

/** A country's name in `locale` ("Germany", "Allemagne"), or the code when it has none. */
export function regionName(code: string, locale: string): string {
  if (!regionNames.has(locale)) {
    let names: Intl.DisplayNames | null = null;
    try {
      names = new Intl.DisplayNames([locale], { type: 'region' });
    } catch {
      // An unknown locale tag: the codes are shown.
    }
    regionNames.set(locale, names);
  }
  return regionNames.get(locale)?.of(code) ?? code;
}

/** The region in the first locale tag that names one ("en-IN", "pt_BR.UTF-8"), upper case; else null. */
export function regionFromLocales(tags: readonly string[]): string | null {
  for (const tag of tags) {
    const region = tag.split(/[-_.@]/).slice(1).find((part) => /^[A-Za-z]{2}$/.test(part));
    if (region) return region.toUpperCase();
  }
  return null;
}

/** The "Works in" choices: every country any plugin's regions name, plus `own`, sorted by name. */
export function countryOptions(
  plugins: { regions?: PluginRegions | null }[],
  own: string | null,
  locale: string
): { code: string; name: string }[] {
  const codes = new Set(plugins.flatMap((p) => (p.regions ? ('only' in p.regions ? p.regions.only : p.regions.except) : [])));
  if (own && codes.size > 0) codes.add(own);
  return [...codes]
    .map((code) => ({ code, name: regionName(code, locale) }))
    .sort((a, b) => a.name.localeCompare(b.name, locale));
}

/** What a card says about where the plugin works: the kind and the country names as one list; null when not known. */
export function regionLine(
  regions: PluginRegions | null | undefined,
  locale: string
): { kind: 'only' | 'except'; countries: string } | null {
  if (!regions) return null;
  const kind = 'only' in regions ? 'only' : 'except';
  const codes = 'only' in regions ? regions.only : regions.except;
  if (codes.length === 0) return null;
  const names = codes.map((code) => regionName(code, locale));
  return { kind, countries: new ListFormat(locale, { type: 'unit', style: 'short' }).format(names) };
}

const SUBTITLE_ORDER: (PluginSubtitles | null)[] = ['hard', 'soft', 'both', null];

/** Plugins grouped by subtitle kind (burned-in, soft, both, not known), keeping their order; empty groups left out. */
export function groupBySubtitles<T extends { subtitles?: PluginSubtitles | null }>(
  plugins: T[]
): { kind: PluginSubtitles | null; plugins: T[] }[] {
  return SUBTITLE_ORDER.map((kind) => ({ kind, plugins: plugins.filter((p) => (p.subtitles ?? null) === kind) })).filter(
    (group) => group.plugins.length > 0
  );
}
