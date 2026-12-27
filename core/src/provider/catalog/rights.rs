use super::*;
use crate::provider::Availability;

// 与登录会话同时失效。权限接口缺字段或请求失败时保留候选，绝不把未知当作免费账号。
#[derive(Default)]
pub(in crate::provider) struct Rights {
    membership: Option<(Instant, Option<bool>)>,
    songs: HashMap<String, (Instant, Availability)>,
}

fn netease(p: &Value) -> Option<Availability> {
    if p["st"].as_i64().is_some_and(|st| st < 0) {
        return Some(Availability::Unavailable);
    }
    match p["pl"].as_i64()? {
        level if level > 0 => Some(Availability::Available),
        0 if p["payed"].as_i64().unwrap_or_default() > 0 => None,
        0 if p["fee"] == 1 => Some(Availability::SubscriptionRequired),
        0 if p["fee"] == 4 => Some(Availability::PurchaseRequired),
        0 if p["freeTrialPrivilege"]["resConsumable"] == true => Some(Availability::PreviewOnly),
        0 => Some(Availability::Unavailable),
        _ => None,
    }
}

fn qq(pay: &Value, vip: Option<bool>) -> Option<Availability> {
    if pay["pay_play"] == 0 || pay["pay_status"] == 1 || pay["time_free"] == 1 {
        return Some(Availability::Available);
    }
    if pay["pay_play"] != 1 || pay["pay_status"] != 0 || pay["time_free"] != 0 {
        return None;
    }
    if pay["pay_month"] == 1 && vip == Some(false) {
        return Some(Availability::SubscriptionRequired);
    }
    if pay["pay_month"] == 0 && pay["price_track"].as_u64()? > 0 {
        return Some(Availability::PurchaseRequired);
    }
    None
}

fn qq_vip(data: &Value) -> Option<bool> {
    let flags = [
        &data["identity"]["vip"],
        &data["identity"]["HugeVip"],
        &data["svip"],
    ];
    if flags.iter().any(|v| v.as_u64().is_some_and(|n| n > 0)) {
        return Some(true);
    }
    flags.iter().all(|v| **v == 0).then_some(false)
}

async fn membership(token: &LoginToken) -> Option<bool> {
    match token {
        LoginToken::Tencent(t) => {
            let account = serde_json::to_value(t).ok()?["music_id"].as_u64()?;
            let data = qq_data(
                token,
                "VipLogin.VipLoginInter",
                "vip_login_base",
                json!({"uin":account}),
            )
            .await
            .ok()?;
            qq_vip(&data)
        }
        LoginToken::Netease(_) => {
            let data = metadata(token, "https://music.163.com/api/nuser/account/get")
                .ok()?
                .send()
                .await
                .ok()?
                .json::<Value>()
                .await
                .ok()?;
            data["profile"]["vipType"].as_u64().map(|v| v > 0)
        }
    }
}

async fn batch(
    token: &LoginToken,
    ids: &[String],
    vip: Option<bool>,
) -> Result<Vec<(String, Availability)>, Error> {
    match token {
        LoginToken::Netease(_) => {
            let songs: Vec<_> = ids
                .iter()
                .filter_map(|id| id.parse::<u64>().ok())
                .map(|id| json!({"id":id}))
                .collect();
            let response = metadata(token, "https://music.163.com/api/v3/song/detail")?
                .form(&[("c", Value::Array(songs).to_string())])
                .send()
                .await
                .map_err(network)?
                .json::<Value>()
                .await
                .map_err(network)?;
            if response["code"] != 200 {
                return Err(Error::NoData);
            }
            Ok(array(&response["privileges"])
                .iter()
                .filter_map(|p| Some((identifier(&p["id"])?, netease(p)?)))
                .collect())
        }
        LoginToken::Tencent(_) => {
            let data = qq_data(token,"music.trackInfo.UniformRuleCtrl","CgiGetTrackInfo",
                json!({"ctx":0,"client":1,"mids":ids,"types":vec![0;ids.len()],"modify_stamp":vec![0;ids.len()]})).await?;
            Ok(array(&data["tracks"])
                .iter()
                .filter_map(|t| Some((t["mid"].as_str()?.to_owned(), qq(&t["pay"], vip)?)))
                .collect())
        }
    }
}

impl ProviderRegistry {
    // 存量歌单和收藏不删除、不改写。只跳过本会话已确认受限的条目。
    pub(crate) fn can_advance_to(&self, key: &crate::session::TrackKey) -> bool {
        self.shared(|s| {
            !s.rights.get(&key.provider)
                .and_then(|r| r.songs.get(&key.source_id))
                .is_some_and(|(until, right)| *until > Instant::now() && *right != Availability::Available)
        })
    }

    pub(crate) fn membership_label(&self, id: &str) -> String {
        self.shared(|s| {
            match s
                .rights
                .get(id)
                .and_then(|r| r.membership)
                .and_then(|(_, v)| v)
            {
                Some(true) => "会员",
                Some(false) => "普通用户",
                None => "",
            }
            .into()
        })
    }

    pub(super) async fn refresh_membership(
        &self,
        id: &str,
        token: &Arc<LoginToken>,
    ) -> Option<bool> {
        if let Some((until, vip)) = self.shared(|s| s.rights.get(id)?.membership)
            && Instant::now() < until
        {
            return vip;
        }
        let vip = tokio::time::timeout(Duration::from_secs(3), membership(token))
            .await
            .ok()
            .flatten();
        self.shared_mut(|s| {
            if s.sessions.get(id).is_some_and(|t| Arc::ptr_eq(t, token)) {
                let r = s.rights.entry(id.into()).or_default();
                if r.membership.and_then(|(_, v)| v) != vip {
                    r.songs.clear();
                }
                r.membership = Some((
                    Instant::now() + Duration::from_secs(if vip.is_some() { 1800 } else { 60 }),
                    vip,
                ));
            }
        });
        vip
    }

    pub(super) async fn filter_songs(
        &self,
        id: &str,
        token: &Arc<LoginToken>,
        rows: &mut Vec<ffi::SearchItem>,
    ) -> Result<(), Error> {
        self.check_session(id, token)?;
        if !self.playable_only() || rows.is_empty() {
            return Ok(());
        }
        let vip = self.refresh_membership(id, token).await;
        let now = Instant::now();
        let missing: Vec<_> = self.shared(|s| {
            let cached = s.rights.get(id);
            rows.iter()
                .filter(|row| {
                    !cached
                        .and_then(|r| r.songs.get(&row.id))
                        .is_some_and(|(until, _)| *until > now)
                })
                .map(|row| row.id.clone())
                .collect()
        });
        // 一次只查一批元数据，不为展示列表逐首请求播放地址。
        let _ = tokio::time::timeout(Duration::from_secs(5), async {
            for chunk in missing.chunks(100) {
                let Ok(results) = batch(token, chunk, vip).await else {
                    break;
                };
                self.shared_mut(|s| {
                    if !s.sessions.get(id).is_some_and(|t| Arc::ptr_eq(t, token)) {
                        return;
                    }
                    let cache = &mut s.rights.entry(id.into()).or_default().songs;
                    cache.retain(|_, (until, _)| *until > now);
                    if cache.len() + results.len() > 4096 {
                        cache.clear();
                    }
                    for (key, right) in results {
                        if chunk.contains(&key) {
                            cache.insert(key, (now + Duration::from_secs(600), right));
                        }
                    }
                });
            }
        })
        .await;
        self.check_session(id, token)?;
        self.shared(|s| {
            if let Some(r) = s.rights.get(id) {
                rows.retain(|row| {
                    !r.songs.get(&row.id).is_some_and(|(until, right)| {
                        *until > now && *right != Availability::Available
                    })
                });
            }
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_rights_override_price_labels() {
        assert_eq!(
            netease(&json!({"fee":1,"pl":320000,"st":0})),
            Some(Availability::Available)
        );
        assert_eq!(
            netease(&json!({"fee":1,"pl":0,"st":0})),
            Some(Availability::SubscriptionRequired)
        );
        assert_eq!(
            netease(&json!({"fee":4,"pl":0})),
            Some(Availability::PurchaseRequired)
        );
        assert_eq!(netease(&json!({"fee":1})), None);
        assert_eq!(
            netease(&json!({"st":-200,"pl":0})),
            Some(Availability::Unavailable)
        );
        let pay = json!({"pay_play":1,"pay_month":1,"pay_status":0,"time_free":0});
        assert_eq!(qq(&pay, None), None);
        assert_eq!(
            qq(&pay, Some(false)),
            Some(Availability::SubscriptionRequired)
        );
        assert_eq!(qq(&pay, Some(true)), None);
        assert_eq!(
            qq(&json!({"pay_play":1,"pay_status":1}), Some(false)),
            Some(Availability::Available)
        );
        assert_eq!(
            qq(&json!({"pay_play":1,"time_free":1}), Some(false)),
            Some(Availability::Available)
        );
        assert_eq!(qq(&json!({}), Some(false)), None);
    }
}
