//! macOS 共享一个钥匙串条目，Windows 沿用各平台独立的凭据。
pub(crate) use platform::{clear, load, save};

#[cfg(target_os = "macos")]
mod platform {
    use crate::{error::Error, provider::ids};
    use security_framework::os::macos::{
        keychain::{SecKeychain, SecPreferencesDomain},
        keychain_item::SecKeychainItem,
    };
    use security_framework_sys::base::errSecItemNotFound;
    use std::{
        collections::BTreeMap,
        sync::{LazyLock, Mutex},
    };

    const SERVICE: &str = "app.musea.player";
    const BUNDLE: &str = "sessions-v1";
    const PROVIDERS: [&str; 3] = [ids::BILIBILI, ids::QQMUSIC, ids::NETEASE];

    // 记录已迁移但已退出的平台，防止残留的旧凭证在下次启动时被重新导入。
    type Sessions = BTreeMap<String, Option<String>>;
    static SESSIONS: LazyLock<Result<Mutex<Sessions>, Error>> =
        LazyLock::new(|| read_sessions(SERVICE).map(Mutex::new));

    fn keychain() -> Result<SecKeychain, Error> {
        SecKeychain::default_for_domain(SecPreferencesDomain::User)
            .map_err(|_| Error::Storage("系统钥匙串不可用".into()))
    }

    fn find(
        chain: &SecKeychain,
        service: &str,
        account: &str,
    ) -> Result<Option<(Vec<u8>, SecKeychainItem)>, Error> {
        match chain.find_generic_password(service, account) {
            Ok((bytes, item)) => Ok(Some((bytes.to_vec(), item))),
            Err(err) if err.code() == errSecItemNotFound => Ok(None),
            Err(_) => Err(Error::Storage("无法读取钥匙串，请授权后重启 Musea".into())),
        }
    }

    fn write(chain: &SecKeychain, service: &str, sessions: &Sessions) -> Result<(), Error> {
        let bytes =
            serde_json::to_vec(sessions).map_err(|_| Error::Storage("登录态编码失败".into()))?;
        chain
            .set_generic_password(service, BUNDLE, &bytes)
            .map_err(|_| Error::Storage("无法保存登录态到钥匙串".into()))?;
        let verified = find(chain, service, BUNDLE)?;
        if !verified.is_some_and(|(saved, _)| saved == bytes) {
            return Err(Error::Storage("钥匙串写入校验失败".into()));
        }
        Ok(())
    }

    fn read_sessions(service: &str) -> Result<Sessions, Error> {
        let chain = keychain()?;
        let mut sessions: Sessions = match find(&chain, service, BUNDLE)? {
            Some((bytes, _)) => serde_json::from_slice(&bytes)
                .map_err(|_| Error::Storage("登录态数据损坏，已停止写入".into()))?,
            None => Sessions::new(),
        };
        let mut old = Vec::new();
        for id in PROVIDERS {
            if sessions.contains_key(id) {
                continue;
            }
            match find(&chain, service, &format!("{id}-session")) {
                Ok(Some((bytes, item))) => {
                    let value = String::from_utf8(bytes)
                        .map_err(|_| Error::Storage("旧登录态编码无效".into()))?;
                    sessions.insert(id.into(), Some(value));
                    old.push(item);
                }
                Ok(None) => {
                    sessions.insert(id.into(), None);
                }
                // 单个条目未授权时不标记已迁移，下次启动再试，不影响其余账号。
                Err(_) => continue,
            }
        }
        #[cfg(debug_assertions)]
        eprintln!(
            "[credentials] legacy={} available={}",
            old.len(),
            sessions.values().flatten().count()
        );
        if !old.is_empty() {
            write(&chain, service, &sessions)?;
            // 复用读取时取得的句柄。只有新条目回读完全一致才清理旧条目。
            for item in old {
                item.delete();
            }
            #[cfg(debug_assertions)]
            eprintln!("[credentials] migration verified");
        }
        Ok(sessions)
    }

    fn access() -> Result<std::sync::MutexGuard<'static, Sessions>, Error> {
        SESSIONS
            .as_ref()
            .map_err(Clone::clone)?
            .lock()
            .map_err(|_| Error::Storage("登录态暂不可用".into()))
    }

    pub fn load(id: &str) -> Result<Option<String>, Error> {
        access()?
            .get(id)
            .cloned()
            .ok_or_else(|| Error::Storage("旧登录态未获访问权限，请重启后允许访问钥匙串".into()))
    }

    fn update(
        service: &str,
        sessions: &mut Sessions,
        id: &str,
        value: Option<String>,
    ) -> Result<(), Error> {
        if !PROVIDERS.contains(&id) {
            return Err(Error::InvalidInput);
        }
        let mut next = sessions.clone();
        next.insert(id.into(), value);
        write(&keychain()?, service, &next)?;
        *sessions = next;
        Ok(())
    }

    pub fn save(id: &str, session: &str) -> Result<(), Error> {
        update(SERVICE, &mut *access()?, id, Some(session.into()))
    }

    pub fn clear(id: &str) -> Result<(), Error> {
        update(SERVICE, &mut *access()?, id, None)
    }

    #[cfg(test)]
    #[test]
    #[ignore = "使用独立的 macOS 钥匙串测试条目"]
    fn isolated_vault_roundtrip() {
        let service = format!("app.musea.test.{}", uuid::Uuid::new_v4());
        let chain = keychain().unwrap();
        for id in PROVIDERS {
            chain
                .add_generic_password(&service, &format!("{id}-session"), id.as_bytes())
                .unwrap();
        }
        let mut sessions = read_sessions(&service).unwrap();
        for id in PROVIDERS {
            assert!(sessions[id].as_deref() == Some(id));
            assert!(
                find(&chain, &service, &format!("{id}-session"))
                    .unwrap()
                    .is_none()
            );
        }
        update(&service, &mut sessions, ids::QQMUSIC, None).unwrap();
        chain
            .add_generic_password(&service, "qqmusic-session", b"stale")
            .unwrap();
        let restored = read_sessions(&service).unwrap();
        assert!(restored[ids::QQMUSIC].is_none());
        assert!(restored[ids::BILIBILI].as_deref() == Some(ids::BILIBILI));
        assert!(restored[ids::NETEASE].as_deref() == Some(ids::NETEASE));
        update(
            &service,
            &mut sessions,
            ids::QQMUSIC,
            Some("renewed".into()),
        )
        .unwrap();
        assert!(read_sessions(&service).unwrap()[ids::QQMUSIC].as_deref() == Some("renewed"));
        find(&chain, &service, "qqmusic-session")
            .unwrap()
            .unwrap()
            .1
            .delete();
        find(&chain, &service, BUNDLE).unwrap().unwrap().1.delete();
    }
}

#[cfg(target_os = "windows")]
mod platform {
    use crate::error::Error;
    use keyring::{Entry, Error::NoEntry};

    fn entry(id: &str) -> Result<Entry, Error> {
        Entry::new("app.musea.player", &format!("{id}-session"))
            .map_err(|_| Error::Storage("系统凭据库不可用".into()))
    }

    pub fn load(id: &str) -> Result<Option<String>, Error> {
        match entry(id)?.get_password() {
            Ok(session) => Ok(Some(session)),
            Err(NoEntry) => Ok(None),
            Err(_) => Err(Error::Storage("无法读取系统凭据库中的登录态".into())),
        }
    }

    pub fn save(id: &str, session: &str) -> Result<(), Error> {
        entry(id)?
            .set_password(session)
            .map_err(|_| Error::Storage("无法保存登录态到系统凭据库".into()))
    }

    pub fn clear(id: &str) -> Result<(), Error> {
        match entry(id)?.delete_credential() {
            Ok(()) | Err(NoEntry) => Ok(()),
            Err(_) => Err(Error::Storage(
                "无法移除登录态，请解锁系统凭据库后重试".into(),
            )),
        }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod platform {
    use crate::error::Error;
    pub fn load(_: &str) -> Result<Option<String>, Error> {
        Ok(None)
    }
    pub fn save(_: &str, _: &str) -> Result<(), Error> {
        Err(Error::Storage("当前平台仅支持本次运行登录".into()))
    }
    pub fn clear(_: &str) -> Result<(), Error> {
        Ok(())
    }
}

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::*;
    #[test]
    #[ignore = "仅在本机使用独立测试条目验证系统凭据库"]
    fn isolated_vault_roundtrip() {
        let id = std::env::var("MUSEA_TEST_VAULT_ID").unwrap();
        assert!(id.starts_with("test-"));
        if std::env::var_os("MUSEA_TEST_VAULT_WRITE").is_some() {
            assert!(load(&id).unwrap().is_none());
            save(&id, "fixture").unwrap();
        } else {
            assert!(load(&id).unwrap().as_deref() == Some("fixture"));
            clear(&id).unwrap();
            assert!(load(&id).unwrap().is_none());
        }
    }
}
