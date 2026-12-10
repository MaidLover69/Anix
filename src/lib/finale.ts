/** True at the last episode of the show; a missing total trusts the lack of a next episode. */
export function isFinaleEpisode(episode: number, total: number | null | undefined): boolean {
  return !total || episode >= total;
}
