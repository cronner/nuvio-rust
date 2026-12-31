use nuvio_core::integrations::{mdblist::MdbListClient, tmdb::TmdbClient};
use nuvio_core::plugins::resolve_imdb_to_tmdb;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// TMDB metadata text is always requested in English.
const TMDB_LANGUAGE: &str = "en-US";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Services {
    pub discord_enabled: bool,
    pub discord_style: String,
    pub discord_scope: String,
    pub portrait: bool,
    pub episode_image: bool,
    pub episode_name: bool,
    pub tmdb_enabled: bool,
    pub tmdb_text: bool,
    pub tmdb_images: bool,
    pub tmdb_details: bool,
    pub tmdb_credits: bool,
    pub tmdb_trailers: bool,
    pub tmdb_productions: bool,
    pub tmdb_networks: bool,
    pub tmdb_episodes: bool,
    pub tmdb_season_posters: bool,
    pub tmdb_similar: bool,
    pub tmdb_collections: bool,
    pub mdblist_hero: bool,
    pub mdblist_enabled: bool,
    pub mdblist_key: String,
    pub providers: Vec<String>,
}

impl Default for Services {
    fn default() -> Self {
        Self {
            discord_enabled: false,
            discord_style: "watching".into(),
            discord_scope: "all".into(),
            portrait: false,
            episode_image: true,
            episode_name: true,
            tmdb_enabled: false,
            tmdb_text: true,
            tmdb_images: true,
            tmdb_details: true,
            tmdb_credits: true,
            tmdb_trailers: true,
            tmdb_productions: true,
            tmdb_networks: true,
            tmdb_episodes: true,
            tmdb_season_posters: true,
            tmdb_similar: true,
            tmdb_collections: true,
            mdblist_hero: false,
            mdblist_enabled: false,
            mdblist_key: String::new(),
            providers: [
                "imdb",
                "tmdb",
                "tomatoes",
                "metacritic",
                "trakt",
                "letterboxd",
                "audience",
                "mal",
            ]
            .map(String::from)
            .to_vec(),
        }
    }
}

impl Services {
    pub async fn enrich(&self, meta: &mut Value, kind: &str, id: &str, key: &str) {
        if !matches!(kind, "movie" | "series" | "tv") {
            return;
        }
        let mut tid = ["moviedb_id", "tmdb_id"]
            .iter()
            .find_map(|field| {
                let val = &meta[*field];
                val.as_u64().or_else(|| val.as_str()?.parse().ok())
            })
            .or_else(|| id.strip_prefix("tmdb:")?.parse().ok());
        let imdb = [Some(id), meta["imdb_id"].as_str(), meta["imdbId"].as_str()]
            .into_iter()
            .flatten()
            .find(|s| {
                s.strip_prefix("tt")
                    .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
            })
            .map(String::from);
        if !key.is_empty()
            && (self.tmdb_enabled || (self.tmdb_collections && kind == "movie"))
            && let Ok(client) = TmdbClient::new(key, TMDB_LANGUAGE)
        {
            if tid.is_none()
                && let Some(imdb) = &imdb
            {
                tid = resolve_imdb_to_tmdb(imdb, kind, key)
                    .await
                    .and_then(|n| n.parse().ok());
            }
            if tid.is_none()
                && kind == "movie"
                && let Some(title) = meta["name"].as_str().map(str::trim).filter(|s| !s.is_empty())
                && let Ok(search) = client.search_multi(title, 1).await
            {
                tid = search
                    .results
                    .into_iter()
                    .find(|r| r.media_type.as_deref().unwrap_or("movie") == "movie")
                    .map(|r| r.id);
            }
            if let Some(tid) = tid
                && let Ok(data) = client.details(kind, tid).await
            {
                meta["tmdb_id"] = json!(tid);
                if self.tmdb_enabled {
                    self.merge_tmdb(meta, &data, kind);
                }
                if self.tmdb_collections
                    && let Some(id) = data["belongs_to_collection"]["id"].as_u64()
                    && let Ok(collection) = client.collection(id).await
                {
                    meta["tmdbCollection"] = collection_cards(&collection["parts"]);
                    meta["collectionName"] = collection["name"].clone();
                }
            }
        }
        if self.mdblist_enabled && !self.mdblist_key.is_empty() && !self.providers.is_empty() {
            let lookup = imdb
                .map(|id| ("imdb", id))
                .or_else(|| tid.map(|n| ("tmdb", n.to_string())));
            if let Some((provider, id)) = lookup
                && let Ok(client) = MdbListClient::new(&self.mdblist_key)
                && let Ok(rows) = client.ratings(provider, kind, &id).await
            {
                meta["externalRatings"] = self.ratings(&rows);
            }
        }
        if meta["ageRating"]
            .as_str()
            .is_none_or(|s| s.trim().is_empty())
        {
            let fallback_cert = [
                meta["app_extras"]["certificationLocal"].as_str(),
                meta["app_extras"]["certification"].as_str(),
                meta["certification"].as_str(),
                meta["rated"].as_str(),
                meta["mpaa"].as_str(),
            ]
            .into_iter()
            .flatten()
            .map(str::trim)
            .find(|s| !s.is_empty());
            if let Some(cert) = fallback_cert {
                meta["ageRating"] = json!(cert);
            }
        }
    }

    fn ratings(&self, rows: &[Value]) -> Value {
        let mut result = Vec::new();
        for row in rows {
            let source = match row["source"].as_str().unwrap_or("") {
                "popcorn" | "tomatoesaudience" => "audience",
                "myanimelist" => "mal",
                src => src,
            };
            let maximum = match source {
                "imdb" | "mal" => 10.0,
                "letterboxd" => 5.0,
                _ => 100.0,
            };
            let raw = row["value"].as_f64().filter(|n| *n >= 0.);
            let score = row["score"]
                .as_f64()
                .filter(|n| (0.0..=100.).contains(n))
                .map(|n| n * maximum / 100.);
            let value = if source == "letterboxd" {
                score.or(raw)
            } else {
                raw.or(score)
            };
            if let Some(value) = value.filter(|n| (0.0..=maximum).contains(n))
                && self.providers.iter().any(|s| s == source)
                && !result.iter().any(|r: &Value| r["source"] == source)
            {
                result.push(json!({"source":source,"value":value,"maximum":maximum}));
            }
        }
        json!(result)
    }

    fn merge_tmdb(&self, meta: &mut Value, data: &Value, kind: &str) {
        copy_text(meta, "imdb_id", &data["external_ids"]["imdb_id"]);
        if self.tmdb_text {
            for (src, dst) in [
                ("title", "name"),
                ("name", "name"),
                ("overview", "description"),
                ("release_date", "releaseInfo"),
                ("first_air_date", "releaseInfo"),
            ] {
                copy_text(meta, dst, &data[src]);
            }
        }
        if self.tmdb_images {
            for (src, dst, size) in [
                ("poster_path", "poster", "w500"),
                ("backdrop_path", "background", "w1280"),
            ] {
                if let Some(url) = image(&data[src], size) {
                    meta[dst] = json!(url);
                }
            }
            if let Some(logo) = select_best_tmdb_logo(&data["images"]["logos"], TMDB_LANGUAGE) {
                meta["logo"] = json!(logo);
            }
        }
        if self.tmdb_details {
            if let Some(rating) = data["vote_average"].as_f64().filter(|r| *r > 0.0) {
                meta["tmdbRating"] = json!(rating);
            }
            copy_text(meta, "status", &data["status"]);
            copy_text(meta, "language", &data["original_language"]);
            let countries = country_codes(&data["production_countries"], &data["origin_country"]);
            if !countries.is_empty() {
                meta["country"] = json!(countries.join(", "));
            }
            if let Some(cert) = select_age_rating(data, kind, TMDB_LANGUAGE) {
                meta["ageRating"] = json!(cert);
            }
            let genres = names(&data["genres"]);
            if !genres.is_empty() {
                meta["genres"] = json!(genres);
            }
            if let Some(n) = data["runtime"]
                .as_u64()
                .or_else(|| data["episode_run_time"][0].as_u64())
                .filter(|n| *n > 0)
            {
                meta["runtime"] = json!(format!("{n} min"));
            }
        }
        if self.tmdb_credits {
            let people = build_people(data, kind);
            if !people.is_empty() {
                meta["castMembers"] = json!(people);
            }
            let dirs = build_director_names(data, kind);
            if !dirs.is_empty() {
                meta["director"] = json!(dirs);
            }
            let writers = build_writer_names(data, kind);
            if !writers.is_empty() {
                meta["writers"] = json!(writers);
            }
        }
        for (enabled, src, str_dst, list_dst) in [
            (
                self.tmdb_productions,
                "production_companies",
                "production",
                "productionCompanies",
            ),
            (
                self.tmdb_networks,
                "networks",
                "networks",
                "networkCompanies",
            ),
        ] {
            if !enabled {
                continue;
            }
            let names = names(&data[src]);
            if !names.is_empty() {
                meta[str_dst] = json!(names.join(", "));
            }
            let companies = build_companies(&data[src]);
            if !companies.is_empty() {
                meta[list_dst] = json!(companies);
            }
        }
        if self.tmdb_trailers
            && let Some(videos) = data["videos"]["results"].as_array()
        {
            let mut trailers: Vec<_> = videos
                .iter()
                .filter(|v| v["site"] == "YouTube")
                .filter_map(|v| {
                    let key = v["key"].as_str()?.trim();
                    if key.is_empty() {
                        return None;
                    }
                    Some(json!({
                        "source": key,
                        "key": key,
                        "name": v["name"].as_str().unwrap_or(""),
                        "type": v["type"].as_str().unwrap_or("Trailer"),
                        "publishedAt": v["published_at"].as_str().unwrap_or(""),
                    }))
                })
                .collect();
            trailers.sort_by_key(|v| if v["type"] == "Trailer" { 0 } else { 1 });
            if !trailers.is_empty() {
                meta["trailers"] = json!(trailers);
            }
        }
        if self.tmdb_similar {
            meta["tmdbSimilar"] = cards(
                &data["recommendations"]["results"],
                kind,
                data["id"].as_u64().unwrap_or_default(),
            );
        }
        if (self.tmdb_season_posters || self.tmdb_episodes)
            && let Some(seasons) = data["seasons"].as_array()
        {
            meta["tmdbSeasons"] = json!(seasons.iter().filter_map(|s| Some(json!({
                "number":s["season_number"].as_u64()?,
                "poster": if self.tmdb_season_posters { image(&s["poster_path"],"w185") } else { None }
            }))).collect::<Vec<_>>());
        }
    }
}

fn copy_text(meta: &mut Value, dst: &str, value: &Value) {
    if value.as_str().is_some_and(|s| !s.trim().is_empty()) {
        meta[dst] = value.clone();
    }
}

fn names(items: &Value) -> Vec<&str> {
    items
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v["name"].as_str())
        .collect()
}

fn country_codes(production_countries: &Value, origin_country: &Value) -> Vec<String> {
    let iso: Vec<String> = production_countries
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| c["iso_3166_1"].as_str().map(str::trim))
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    if !iso.is_empty() {
        return iso;
    }
    let origins: Vec<String> = origin_country
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| c.as_str().map(str::trim))
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    if !origins.is_empty() {
        return origins;
    }
    names(production_countries)
        .into_iter()
        .map(str::to_string)
        .collect()
}

fn preferred_age_regions(language: &str) -> Vec<String> {
    let mut regions = Vec::new();
    let mut parts = language.trim().split('-');
    let lang = parts.next().unwrap_or("").to_ascii_lowercase();
    if let Some(reg) = parts.next() {
        let up = reg.trim().to_ascii_uppercase();
        if up.len() == 2 {
            regions.push(up);
        }
    } else if !lang.is_empty() {
        let mapped = match lang.as_str() {
            "es" => Some("ES"),
            "fr" => Some("FR"),
            "de" => Some("DE"),
            "it" => Some("IT"),
            "ja" => Some("JP"),
            "ko" => Some("KR"),
            _ => None,
        };
        if let Some(m) = mapped {
            regions.push(m.to_string());
        }
    }
    for fallback in ["US", "GB"] {
        if !regions.iter().any(|r| r == fallback) {
            regions.push(fallback.to_string());
        }
    }
    regions
}

fn select_age_rating(data: &Value, kind: &str, language: &str) -> Option<String> {
    let regions = preferred_age_regions(language);
    if matches!(kind, "series" | "tv") {
        let results = data["content_ratings"]["results"].as_array()?;
        for region in &regions {
            if let Some(found) = results.iter().find(|r| {
                r["iso_3166_1"]
                    .as_str()
                    .is_some_and(|iso| iso.eq_ignore_ascii_case(region))
            }) && let Some(cert) = found["rating"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                return Some(cert.to_string());
            }
        }
        return results
            .iter()
            .filter_map(|r| r["rating"].as_str().map(str::trim))
            .find(|s| !s.is_empty())
            .map(str::to_string);
    }

    let results = data["release_dates"]["results"].as_array()?;
    for region in &regions {
        if let Some(found) = results.iter().find(|r| {
            r["iso_3166_1"]
                .as_str()
                .is_some_and(|iso| iso.eq_ignore_ascii_case(region))
        }) && let Some(cert) = found["release_dates"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|d| d["certification"].as_str().map(str::trim))
            .find(|s| !s.is_empty())
        {
            return Some(cert.to_string());
        }
    }
    results
        .iter()
        .flat_map(|r| r["release_dates"].as_array().into_iter().flatten())
        .filter_map(|d| d["certification"].as_str().map(str::trim))
        .find(|s| !s.is_empty())
        .map(str::to_string)
}

fn select_best_tmdb_logo(logos: &Value, language: &str) -> Option<String> {
    let entries = logos.as_array()?;
    let base = language
        .split(['-', '_'])
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("en");

    let pick = |lang_filter: Option<&str>, allow_svg: bool| -> Option<String> {
        entries.iter().find_map(|entry| {
            let path = entry["file_path"].as_str()?.trim();
            if path.is_empty() || (!allow_svg && path.to_ascii_lowercase().ends_with(".svg")) {
                return None;
            }
            let lang = entry["iso_639_1"].as_str().map(str::trim);
            let matches = match lang_filter {
                Some(target) => lang.is_some_and(|l| l.eq_ignore_ascii_case(target)),
                None => lang.is_none() || lang == Some(""),
            };
            if matches {
                image(&entry["file_path"], "w500")
            } else {
                None
            }
        })
    };

    pick(Some(base), false)
        .or_else(|| pick(Some("en"), false))
        .or_else(|| pick(None, false))
        .or_else(|| entries.iter().find_map(|e| image(&e["file_path"], "w500")))
}

fn build_companies(items: &Value) -> Vec<Value> {
    items
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| {
            let name = c["name"].as_str()?.trim();
            if name.is_empty() {
                return None;
            }
            Some(json!({
                "id": c["id"],
                "name": name,
                "logo": image(&c["logo_path"], "w300"),
            }))
        })
        .collect()
}

fn build_director_names(data: &Value, kind: &str) -> Vec<String> {
    let mut out = Vec::new();
    if matches!(kind, "series" | "tv") {
        for c in data["created_by"].as_array().into_iter().flatten() {
            if let Some(name) = c["name"].as_str().map(str::trim).filter(|s| !s.is_empty())
                && !out.iter().any(|n: &String| n.eq_ignore_ascii_case(name))
            {
                out.push(name.to_string());
            }
        }
        return out;
    }
    for c in data["credits"]["crew"].as_array().into_iter().flatten() {
        if c["job"]
            .as_str()
            .is_some_and(|j| j.eq_ignore_ascii_case("Director"))
            && let Some(name) = c["name"].as_str().map(str::trim).filter(|s| !s.is_empty())
            && !out.iter().any(|n: &String| n.eq_ignore_ascii_case(name))
        {
            out.push(name.to_string());
        }
    }
    out
}

fn push_person(
    combined: &mut Vec<Value>,
    seen: &mut std::collections::HashSet<String>,
    id: &Value,
    name: Option<&str>,
    role: &str,
    profile_path: &Value,
) {
    let Some(name) = name.map(str::trim).filter(|s| !s.is_empty()) else {
        return;
    };
    let key = format!("{}|{}", name.to_lowercase(), role.to_lowercase());
    if !seen.insert(key) {
        return;
    }
    combined.push(json!({
        "id": id,
        "name": name,
        "character": role,
        "photo": image(profile_path, "w185"),
    }));
}

fn build_writer_names(data: &Value, kind: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut push = |name: Option<&str>| {
        let Some(name) = name.map(str::trim).filter(|s| !s.is_empty()) else {
            return;
        };
        if !out.iter().any(|n| n.eq_ignore_ascii_case(name)) {
            out.push(name.to_string());
        }
    };
    if matches!(kind, "series" | "tv") {
        for c in data["created_by"].as_array().into_iter().flatten() {
            push(c["name"].as_str());
        }
    }
    for c in data["credits"]["crew"].as_array().into_iter().flatten() {
        let job = c["job"].as_str().unwrap_or("").to_ascii_lowercase();
        if job == "writer" || job == "screenplay" || job == "story" {
            push(c["name"].as_str());
        }
    }
    out
}

fn build_people(data: &Value, kind: &str) -> Vec<Value> {
    let is_series = matches!(kind, "series" | "tv");
    let mut combined: Vec<Value> = Vec::new();
    let mut seen = std::collections::HashSet::new();

    if is_series {
        for c in data["created_by"].as_array().into_iter().flatten() {
            push_person(
                &mut combined,
                &mut seen,
                &c["id"],
                c["name"].as_str(),
                "Creator",
                &c["profile_path"],
            );
        }
    }
    if combined.is_empty() {
        for c in data["credits"]["crew"].as_array().into_iter().flatten() {
            if c["job"]
                .as_str()
                .is_some_and(|j| j.eq_ignore_ascii_case("Director"))
            {
                push_person(
                    &mut combined,
                    &mut seen,
                    &c["id"],
                    c["name"].as_str(),
                    "Director",
                    &c["profile_path"],
                );
            }
        }
    }
    if combined.is_empty() {
        for c in data["credits"]["crew"].as_array().into_iter().flatten() {
            let job = c["job"].as_str().unwrap_or("").to_ascii_lowercase();
            if job.contains("writer") || job.contains("screenplay") {
                push_person(
                    &mut combined,
                    &mut seen,
                    &c["id"],
                    c["name"].as_str(),
                    "Writer",
                    &c["profile_path"],
                );
            }
        }
    }

    for c in data["credits"]["cast"]
        .as_array()
        .into_iter()
        .flatten()
        .take(24)
    {
        let role = c["character"].as_str().unwrap_or("").trim();
        push_person(
            &mut combined,
            &mut seen,
            &c["id"],
            c["name"].as_str(),
            role,
            &c["profile_path"],
        );
    }

    combined
}

fn image(path: &Value, size: &str) -> Option<String> {
    let path = path.as_str()?.strip_prefix('/')?;
    Some(format!("https://image.tmdb.org/t/p/{size}/{path}"))
}

fn cards(items: &Value, kind: &str, current_id: u64) -> Value {
    json!(items.as_array().into_iter().flatten().filter_map(|v| {
        let id = v["id"].as_u64()?;
        if id == current_id { return None; }
        Some(json!({
            "id": format!("tmdb:{id}"), "type":if kind == "movie" {"movie"} else {"series"},
            "name":v["title"].as_str().or_else(||v["name"].as_str())?,
            "description":v["overview"],"poster":image(&v["poster_path"],"w342"),"banner":image(&v["backdrop_path"],"w1280")
        }))
    }).collect::<Vec<_>>())
}

fn collection_cards(items: &Value) -> Value {
    let mut parts: Vec<&Value> = items.as_array().into_iter().flatten().collect();
    parts.sort_by(|a, b| {
        let da = a["release_date"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("9999-99-99");
        let db = b["release_date"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("9999-99-99");
        da.cmp(db)
    });
    json!(parts.into_iter().filter_map(|v| {
        let id = v["id"].as_u64()?;
        let name = v["title"].as_str().or_else(|| v["name"].as_str())?.trim();
        if name.is_empty() {
            return None;
        }
        let release_date = v["release_date"].as_str().unwrap_or("").trim();
        let release_year = release_date.get(..4).filter(|y| y.chars().all(|c| c.is_ascii_digit()));
        let poster = image(&v["poster_path"], "w500").or_else(|| image(&v["backdrop_path"], "w780"));
        let banner = image(&v["backdrop_path"], "w1280").or_else(|| image(&v["poster_path"], "w780"));
        let rating = v["vote_average"].as_f64().filter(|r| *r > 0.0).map(|r| format!("{r:.1}"));
        Some(json!({
            "id": format!("tmdb:{id}"),
            "type": "movie",
            "name": name,
            "description": v["overview"],
            "poster": poster,
            "banner": banner,
            "release_info": release_year,
            "imdb_rating": rating,
        }))
    }).collect::<Vec<_>>())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, PartialEq, Eq)]
    struct ReconciledDates {
        primary: String,
        streaming_date: Option<String>,
        tv_date: Option<String>,
    }

    fn parse_ymd_days(date_str: &str) -> Option<i64> {
        let raw = date_str.trim().get(..10)?;
        let mut parts = raw.split('-');
        let y: i64 = parts.next()?.parse().ok()?;
        let m: i64 = parts.next()?.parse().ok()?;
        let d: i64 = parts.next()?.parse().ok()?;
        if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
            return None;
        }
        let y_adj = y - i64::from(m <= 2);
        let era = y_adj.div_euclid(400);
        let yoe = y_adj.rem_euclid(400);
        let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        Some(era * 146_097 + doe - 719_468)
    }

    fn reconcile_episode_dates(
        tmdb_date: Option<&str>,
        tvmaze_date: Option<&str>,
        has_web_channel: bool,
        has_network: bool,
    ) -> Option<ReconciledDates> {
        let td = tmdb_date.map(str::trim).filter(|s| s.len() >= 10).map(|s| &s[..10]);
        let md = tvmaze_date.map(str::trim).filter(|s| s.len() >= 10).map(|s| &s[..10]);
        match (td, md) {
            (Some(td), Some(md)) => {
                if td == md {
                    return Some(ReconciledDates {
                        primary: md.to_string(),
                        streaming_date: has_web_channel.then(|| md.to_string()),
                        tv_date: has_network.then(|| md.to_string()),
                    });
                }
                let diff = parse_ymd_days(td)
                    .zip(parse_ymd_days(md))
                    .map(|(a, b)| (a - b).abs())
                    .unwrap_or(999);
                if diff <= 14 {
                    if has_web_channel {
                        if md < td {
                            // Streaming drops earlier than linear TV (e.g. Paramount+ Friday vs Showtime Sunday).
                            return Some(ReconciledDates {
                                primary: md.to_string(),
                                streaming_date: Some(md.to_string()),
                                tv_date: Some(td.to_string()),
                            });
                        }
                        return Some(ReconciledDates {
                            primary: td.to_string(),
                            streaming_date: Some(td.to_string()),
                            tv_date: Some(md.to_string()),
                        });
                    }
                    if td < md {
                        return Some(ReconciledDates {
                            primary: td.to_string(),
                            streaming_date: Some(td.to_string()),
                            tv_date: Some(md.to_string()),
                        });
                    }
                    return Some(ReconciledDates {
                        primary: md.to_string(),
                        streaming_date: None,
                        tv_date: has_network.then(|| md.to_string()),
                    });
                }
                let primary = if has_web_channel { md } else { td };
                Some(ReconciledDates {
                    primary: primary.to_string(),
                    streaming_date: has_web_channel.then(|| md.to_string()),
                    tv_date: if has_network || td != md {
                        Some(td.to_string())
                    } else {
                        None
                    },
                })
            }
            (None, Some(md)) => Some(ReconciledDates {
                primary: md.to_string(),
                streaming_date: has_web_channel.then(|| md.to_string()),
                tv_date: has_network.then(|| md.to_string()),
            }),
            (Some(td), None) => Some(ReconciledDates {
                primary: td.to_string(),
                streaming_date: None,
                tv_date: Some(td.to_string()),
            }),
            (None, None) => None,
        }
    }

    /// Canonical English crew role; the UI translates it for display.
    fn localize_crew_job(job: &str) -> String {
        match job.trim().to_ascii_lowercase().as_str() {
            "director" => "Director".into(),
            "writer" | "screenplay" => "Writer".into(),
            "producer" => "Producer".into(),
            "executive producer" => "Executive Producer".into(),
            "creator" => "Creator".into(),
            _ => job.trim().to_string(),
        }
    }

    fn map_person_credits(rows: Option<&Vec<Value>>, is_crew: bool) -> Vec<Value> {
        let mut seen = std::collections::HashSet::new();
        rows.into_iter()
            .flatten()
            .filter_map(|c| {
                let media_type = c["media_type"].as_str()?;
                if media_type != "movie" && media_type != "tv" {
                    return None;
                }
                let tmdb_id = c["id"].as_u64()?;
                if !seen.insert(tmdb_id) {
                    return None;
                }
                let title = c["title"]
                    .as_str()
                    .or_else(|| c["name"].as_str())
                    .filter(|t| !t.trim().is_empty())?;
                let poster = image(&c["poster_path"], "w342").or_else(|| image(&c["backdrop_path"], "w780"));
                poster.as_ref()?;
                let date = c["release_date"]
                    .as_str()
                    .or_else(|| c["first_air_date"].as_str())
                    .unwrap_or("");
                let role = if is_crew {
                    localize_crew_job(c["job"].as_str().or_else(|| c["department"].as_str()).unwrap_or(""))
                } else {
                    c["character"].as_str().unwrap_or("").to_string()
                };
                Some(json!({
                    "id": format!("tmdb:{tmdb_id}"),
                    "tmdbId": tmdb_id,
                    "type": if media_type == "movie" { "movie" } else { "series" },
                    "name": title,
                    "character": role,
                    "poster": poster,
                    "banner": image(&c["backdrop_path"], "w1280"),
                    "rating": c["vote_average"],
                    "year": date.get(0..4).unwrap_or(""),
                }))
            })
            .collect()
    }
    #[test]
    fn enrichment_preserves_disabled_fields_and_addon_episodes() {
        let prefs = Services {
            tmdb_text: false,
            tmdb_images: false,
            ..Default::default()
        };
        let mut meta = json!({"name":"Original","poster":"addon","videos":[{"id":"addon:1"}]});
        prefs.merge_tmdb(
            &mut meta,
            &json!({
                "name":"TMDB","poster_path":"/other","genres":[{"name":"Anime"}],
                "seasons":[{"season_number":1,"poster_path":"/season.jpg"}],
                "recommendations":{"results":[{"id":21,"name":"Other series"}]}
            }),
            "series",
        );
        assert_eq!(meta["name"], "Original");
        assert_eq!(meta["poster"], "addon");
        assert_eq!(meta["videos"][0]["id"], "addon:1");
        assert_eq!(meta["genres"][0], "Anime");
        assert_eq!(meta["tmdbSimilar"][0]["id"], "tmdb:21");
        assert_eq!(meta["tmdbSeasons"][0]["number"], 1);
    }

    #[test]
    fn rating_units_aliases_and_disabled_sources() {
        let prefs = Services {
            providers: vec!["imdb".into(), "letterboxd".into(), "audience".into()],
            ..Default::default()
        };
        let result = prefs.ratings(&[
            json!({"source":"imdb","value":8.3}),
            json!({"source":"letterboxd","score":90}),
            json!({"source":"popcorn","value":80}),
            json!({"source":"audience","score":80}),
            json!({"source":"mal","value":8}),
        ]);
        assert_eq!(result.as_array().unwrap().len(), 3);
        assert_eq!(result[0]["maximum"], 10.0);
        assert_eq!(result[1]["value"], 4.5);
        assert_eq!(result[2]["source"], "audience");
    }

    #[test]
    fn tmdb_rating_follows_details_switch() {
        let prefs = Services {
            tmdb_details: false,
            ..Default::default()
        };
        let mut meta = json!({});
        prefs.merge_tmdb(&mut meta, &json!({"vote_average": 8.1}), "series");
        assert!(meta.get("tmdbRating").is_none());
        let prefs = Services::default();
        let mut meta = json!({});
        prefs.merge_tmdb(&mut meta, &json!({"vote_average": 8.1}), "series");
        assert_eq!(meta["tmdbRating"], 8.1);
        let mut meta = json!({});
        prefs.merge_tmdb(&mut meta, &json!({"vote_average": 0}), "series");
        assert!(meta.get("tmdbRating").is_none());
    }

    #[test]
    fn enrichment_includes_director_first_productions_trailers_cert_and_crew() {
        let prefs = Services::default();
        let mut meta = json!({"name": "The Hunger Games"});
        prefs.merge_tmdb(
            &mut meta,
            &json!({
                "title": "The Hunger Games",
                "status": "Released",
                "vote_average": 7.5,
                "original_language": "en",
                "runtime": 142,
                "production_countries": [{"iso_3166_1": "US", "name": "United States"}],
                "production_companies": [
                    {"id": 1632, "name": "Lionsgate", "logo_path": "/cisLn1YAUuptXVBa0xjq7ST9cH0.png"}
                ],
                "release_dates": {
                    "results": [
                        {"iso_3166_1": "US", "release_dates": [{"certification": "PG-13"}]},
                        {"iso_3166_1": "BR", "release_dates": [{"certification": "14"}]}
                    ]
                },
                "credits": {
                    "crew": [{"id": 18357, "name": "Gary Ross", "job": "Director", "profile_path": "/dir.jpg"}],
                    "cast": [{"id": 72129, "name": "Jennifer Lawrence", "character": "Katniss Everdeen", "profile_path": "/kat.jpg"}]
                },
                "videos": {
                    "results": [
                        {"site": "YouTube", "type": "Teaser", "key": "abc", "name": "Official Teaser", "published_at": "2011-08-01T00:00:00Z"},
                        {"site": "YouTube", "type": "Trailer", "key": "xyz", "name": "Trailer - The Hunger Games", "published_at": "2011-11-14T00:00:00Z"}
                    ]
                }
            }),
            "movie",
        );

        assert_eq!(meta["country"], "US");
        assert_eq!(meta["tmdbRating"], 7.5);
        assert_eq!(meta["ageRating"], "PG-13");
        assert_eq!(meta["castMembers"][0]["name"], "Gary Ross");
        assert_eq!(meta["castMembers"][0]["character"], "Director");
        assert_eq!(meta["castMembers"][1]["name"], "Jennifer Lawrence");
        assert_eq!(meta["productionCompanies"][0]["name"], "Lionsgate");
        assert!(meta["productionCompanies"][0]["logo"].as_str().unwrap().contains("w300"));
        assert_eq!(meta["trailers"][0]["key"], "xyz");
        assert_eq!(meta["trailers"][0]["name"], "Trailer - The Hunger Games");

        let crew = map_person_credits(
            Some(&vec![json!({
                "id": 70160,
                "media_type": "movie",
                "title": "The Hunger Games",
                "job": "Director",
                "poster_path": "/poster.jpg",
                "vote_average": 7.2,
                "release_date": "2012-03-12"
            })]),
            true,
        );
        assert_eq!(crew.len(), 1);
        assert_eq!(crew[0]["character"], "Director");

        // Collections stay chronologically ordered and keep the active movie in the franchise rail.
        let ordered = collection_cards(&json!([
            {"id": 102, "title": "Mockingjay - Part 1", "release_date": "2014-11-20", "poster_path": "/p3.jpg"},
            {"id": 100, "title": "The Hunger Games", "release_date": "2012-03-12", "poster_path": "/p1.jpg", "backdrop_path": "/b1.jpg", "vote_average": 7.21},
            {"id": 101, "title": "Catching Fire", "release_date": "2013-11-15", "poster_path": "/p2.jpg"}
        ]));
        let arr = ordered.as_array().unwrap();
        assert_eq!(arr.len(), 3);
        assert_eq!(arr[0]["name"], "The Hunger Games");
        assert_eq!(arr[0]["release_info"], "2012");
        assert_eq!(arr[1]["name"], "Catching Fire");
        assert_eq!(arr[2]["name"], "Mockingjay - Part 1");
    }

    #[test]
    fn reconciles_dexter_streaming_friday_over_linear_sunday() {
        // Paramount+ drops Friday (2026-11-27), Showtime linear TV airs Sunday (2026-11-29).
        let rec = reconcile_episode_dates(Some("2026-11-29"), Some("2026-11-27"), true, false)
            .expect("reconciled");
        assert_eq!(rec.primary, "2026-11-27");
        assert_eq!(rec.streaming_date.as_deref(), Some("2026-11-27"));
        assert_eq!(rec.tv_date.as_deref(), Some("2026-11-29"));

        // Matching dates preserve platform vs network distinction.
        let same = reconcile_episode_dates(Some("2026-12-04"), Some("2026-12-04"), true, true)
            .expect("same");
        assert_eq!(same.primary, "2026-12-04");
        assert_eq!(same.streaming_date.as_deref(), Some("2026-12-04"));
        assert_eq!(same.tv_date.as_deref(), Some("2026-12-04"));

        // TVMaze-only fallback works when TMDB is disabled.
        let mz_only = reconcile_episode_dates(None, Some("2026-12-11"), true, false)
            .expect("tvmaze only");
        assert_eq!(mz_only.primary, "2026-12-11");
        assert_eq!(mz_only.streaming_date.as_deref(), Some("2026-12-11"));
        assert_eq!(mz_only.tv_date, None);
    }
}
