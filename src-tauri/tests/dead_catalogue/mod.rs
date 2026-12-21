//! A catalogue that cannot be reached, so code that asks for a title hint never makes a live
//! request: every source is marked down and the endpoints are a closed loopback port.

use anix_lib::catalogue::{install, Catalogue, Endpoints, Source};
use std::sync::Arc;

pub fn install_dead_catalogue() {
    let at = |p: &str| format!("http://127.0.0.1:9/{}", p);
    let endpoints = Endpoints {
        anilist: at("a"),
        mal: at("m"),
        kitsu: at("k"),
        shikimori: at("s"),
        shikimori_studios: at("ss"),
        comick: at("c"),
        jikan: at("j"),
        imdb: at("i"),
        arm: at("arm"),
        anizip: at("z"),
    };
    install(Arc::new(Catalogue::with_endpoints(reqwest::Client::new(), None, endpoints, None).with_down(Source::ALL.to_vec())));
}
