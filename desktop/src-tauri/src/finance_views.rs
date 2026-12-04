//! Fixed read-only finance capability; invalidation never contacts the game.
use crate::live_game::LiveGame;
use fm27_core::bridge::FinanceTables;
use std::sync::{Arc, Mutex, Weak};

pub fn adapter(game: Arc<LiveGame>) -> FinanceTables {
    let clear_game = game.clone();
    FinanceTables {
        read: Arc::new(move |request| {
            let game = game.clone();
            Box::pin(async move {
                game.finance_page(request)
                    .await
                    .map_err(fm27_core::Error::Invalid)
            })
        }),
        clear: Arc::new(move || {
            clear_game
                .clear_finance_cache()
                .map_err(fm27_core::Error::Invalid)
        }),
    }
}

pub fn dynamic_adapter(slot: Arc<tokio::sync::Mutex<Option<Arc<LiveGame>>>>) -> FinanceTables {
    // Register weak references before a read starts. A synchronous policy
    // clear can revoke all in-flight/retained caches without acquiring the
    // asynchronous slot mutex or prolonging an old game's lifetime.
    let known: Arc<Mutex<Vec<Weak<LiveGame>>>> = Arc::new(Mutex::new(Vec::new()));
    let clear_known = known.clone();
    FinanceTables {
        read: Arc::new(move |request| {
            let slot = slot.clone();
            let known = known.clone();
            Box::pin(async move {
                let game = slot.lock().await.as_ref().cloned().ok_or_else(|| {
                    fm27_core::Error::Invalid("Önce Load Game ile güncel kariyeri oku.".into())
                })?;
                let stale_games = {
                    let mut known = known.lock().map_err(|_| {
                        fm27_core::Error::Invalid("Mali tablo bağlantısı kullanılamıyor.".into())
                    })?;
                    known.retain(|entry| entry.strong_count() > 0);
                    let candidate = Arc::downgrade(&game);
                    if !known.iter().any(|entry| entry.ptr_eq(&candidate)) {
                        known.push(candidate.clone());
                    }
                    known
                        .iter()
                        .filter(|entry| !entry.ptr_eq(&candidate))
                        .filter_map(Weak::upgrade)
                        .collect::<Vec<_>>()
                };
                // A replacement host must not retain an older host's tables;
                // rotating its epoch also rejects a late in-flight publisher.
                for old in stale_games {
                    old.clear_finance_cache()
                        .map_err(fm27_core::Error::Invalid)?;
                }
                game.finance_page(request)
                    .await
                    .map_err(fm27_core::Error::Invalid)
            })
        }),
        clear: Arc::new(move || {
            let games = {
                let mut known = clear_known.lock().map_err(|_| {
                    fm27_core::Error::Invalid("Mali tablo bağlantısı kullanılamıyor.".into())
                })?;
                known.retain(|entry| entry.strong_count() > 0);
                known.iter().filter_map(Weak::upgrade).collect::<Vec<_>>()
            };
            for game in games {
                game.clear_finance_cache()
                    .map_err(fm27_core::Error::Invalid)?;
            }
            Ok(())
        }),
    }
}
