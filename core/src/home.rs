//! 首页混排只返回 ID，图片、缓存和翻页时机由各端管理。
use crate::{HomeBatch, HomeCandidate};

pub fn home_batch(
    rows: Vec<HomeCandidate>,
    mut recent: Vec<String>,
    mut heroes: Vec<String>,
    current: Vec<String>,
) -> HomeBatch {
    let ids = select(rows, &recent, &heroes, &current);
    if let Some(hero) = ids.first() {
        recent.retain(|id| !ids.contains(id));
        recent.extend(ids.iter().cloned());
        recent.drain(..recent.len().saturating_sub(60));
        heroes.retain(|id| id != hero);
        heroes.push(hero.clone());
        heroes.drain(..heroes.len().saturating_sub(12));
    }
    HomeBatch {
        ids,
        recent,
        heroes,
    }
}

fn select(
    mut rows: Vec<HomeCandidate>,
    recent: &[String],
    heroes: &[String],
    current: &[String],
) -> Vec<String> {
    for row in &mut rows {
        row.title = row.title.trim().to_lowercase();
    }
    rows.retain(|r| !r.id.is_empty() && !r.title.is_empty());
    let age = |r: &HomeCandidate| recent.iter().position(|id| id == &r.id);
    let previous = |r: &HomeCandidate| current.contains(&r.id);
    let mut batch: Vec<&HomeCandidate> = Vec::new();
    for slot in 0..6 {
        let prefer_personal = slot == 0 || slot == 3;
        let best = rows
            .iter()
            .filter(|r| !batch.iter().any(|b| b.id == r.id || b.title == r.title))
            .min_by_key(|r| {
                (
                    previous(r),
                    age(r).is_some(),
                    r.bundled,
                    slot == 0 && heroes.contains(&r.id),
                    r.personal != prefer_personal,
                    age(r),
                )
            });
        let Some(row) = best else { break };
        batch.push(row);
    }
    batch.into_iter().map(|r| r.id.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_is_bounded_and_repeated_ids_move_to_the_end() {
        let history: Vec<_> = (0..60).map(|id| id.to_string()).collect();
        let batch = home_batch(pool(61), history.clone(), history[..12].to_vec(), vec![]);
        assert_eq!(batch.ids[0], "60");
        assert_eq!(batch.heroes.len(), 12);
        assert_eq!(batch.heroes.last(), batch.ids.first());
        assert_eq!(batch.recent.len(), 60);
        assert!(batch.recent.ends_with(&batch.ids));
        assert_eq!(
            batch
                .recent
                .iter()
                .collect::<std::collections::HashSet<_>>()
                .len(),
            60
        );
    }

    fn pool(n: usize) -> Vec<HomeCandidate> {
        (0..n)
            .map(|i| HomeCandidate {
                id: i.to_string(),
                title: format!("Song {i}"),
                bundled: false,
                personal: i >= 12,
            })
            .collect()
    }

    #[test]
    fn mixes_personal_with_discovery() {
        let batch = home_batch(pool(24), vec![], vec![], vec![]).ids;
        assert_eq!(batch, ["12", "0", "1", "13", "2", "3"]);
    }

    #[test]
    fn rotates_after_restart_and_avoids_recent_heroes() {
        let last = home_batch(pool(12), vec![], vec![], vec![]).ids;
        let next = home_batch(pool(12), last.clone(), vec!["6".into()], vec![]).ids;
        assert_eq!(next[0], "7");
        assert!(next.iter().all(|id| !last.contains(id)));
    }

    #[test]
    fn small_pool_reuses_only_when_needed() {
        let last = home_batch(pool(7), vec![], vec![], vec![]).ids;
        let next = home_batch(pool(7), last.clone(), vec![], last).ids;
        assert_eq!(next.len(), 6);
        assert_eq!(next[0], "6");
    }

    #[test]
    fn deduplicates_and_prefers_online() {
        let mut rows = pool(8);
        rows[0].bundled = true;
        rows[2].title = " SONG 1 ".into();
        rows[3].id = "1".into();
        assert_eq!(
            home_batch(rows, vec![], vec![], vec![]).ids,
            ["1", "4", "5", "6", "7", "0"]
        );
    }
}
