// The extension `dev selftest` runs against a loopback server: search, episodes, one server.
class Provider {
  getSettings() {
    return { episodeServers: ['main'], supportsDub: false };
  }
  async search(opts) {
    const answer = await fetch('__BASE__/search?q=' + encodeURIComponent(opts.query));
    return await answer.json();
  }
  async findEpisodes(id) {
    const answer = await fetch('__BASE__/episodes?id=' + encodeURIComponent(id));
    return await answer.json();
  }
  async findEpisodeServer(episode, server) {
    const answer = await fetch('__BASE__/server?id=' + encodeURIComponent(episode.id) + '&server=' + encodeURIComponent(server));
    return await answer.json();
  }
}
