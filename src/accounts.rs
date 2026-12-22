//! Several Microsoft accounts. `Config::ms_session` and `ms_profile` always describe the chosen one; all of them (with
//! their encrypted sessions) are kept in the extra field `msAccounts`, which never leaves the backend.
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::store::{Account, Config};

pub const KEY: &str = "msAccounts";

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Saved {
    pub name: String,
    pub uuid: String,
    /// Encrypted refresh token.
    pub session: String,
}

fn chosen(c: &Config) -> Option<Account> {
    if c.ms_session.is_empty() {
        return None;
    }
    if !c.ms_profile.name.is_empty() {
        Some(c.ms_profile.clone())
    } else {
        (c.account.kind == "microsoft").then(|| c.account.clone())
    }
}

/// All accounts; the one from before 3.7 (no list yet) is included.
pub fn list(c: &Config) -> Vec<Saved> {
    let mut l: Vec<Saved> = c.extra.get(KEY).and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default();
    if let Some(a) = chosen(c) {
        let uuid = a.uuid.unwrap_or_default();
        match l.iter_mut().find(|x| x.uuid == uuid) {
            Some(x) => x.session = c.ms_session.clone(),
            None => l.insert(0, Saved { name: a.name, uuid, session: c.ms_session.clone() }),
        }
    }
    l
}

/// What the interface may see.
pub fn public(c: &Config) -> Value {
    json!(list(c).iter().map(|a| json!({"name": a.name, "uuid": a.uuid})).collect::<Vec<_>>())
}

fn put(c: &mut Config, l: &[Saved]) {
    c.extra.insert(KEY.into(), json!(l));
}

fn choose(c: &mut Config, a: &Saved) {
    c.ms_session = a.session.clone();
    c.ms_profile = Account { kind: "microsoft".into(), name: a.name.clone(), uuid: Some(a.uuid.clone()) };
    c.account = c.ms_profile.clone();
}

/// After signing in: remembers the account and switches to it.
pub fn signed_in(c: &mut Config, name: &str, uuid: &str, session: String) {
    let mut l = list(c);
    let a = Saved { name: name.into(), uuid: uuid.into(), session };
    match l.iter_mut().find(|x| x.uuid == uuid) {
        Some(x) => *x = a.clone(),
        None => l.push(a.clone()),
    }
    put(c, &l);
    choose(c, &a);
}

/// After refreshing a session. The player may have switched to another account in the meantime – then only the list changes.
pub fn refreshed(c: &mut Config, name: &str, uuid: &str, session: String) {
    let current = chosen(c).and_then(|a| a.uuid).as_deref() == Some(uuid);
    let mut l = list(c);
    let Some(x) = l.iter_mut().find(|x| x.uuid == uuid) else { return };
    *x = Saved { name: name.into(), uuid: uuid.into(), session };
    let x = x.clone();
    put(c, &l);
    if current {
        let ms = c.account.kind == "microsoft";
        let before = c.account.clone();
        choose(c, &x);
        if !ms {
            c.account = before;
        }
    }
}

/// Switches to an account (None = the last used one). False when there is no such account.
pub fn switch(c: &mut Config, uuid: Option<&str>) -> bool {
    let l = list(c);
    let want = uuid.map(String::from).or_else(|| chosen(c).and_then(|a| a.uuid));
    let Some(a) = l.iter().find(|a| Some(&a.uuid) == want.as_ref()).cloned() else { return false };
    put(c, &l);
    choose(c, &a);
    true
}

/// Signs out of one account (None = the chosen one). When it was in use, the player is left with an offline nick.
pub fn sign_out(c: &mut Config, uuid: Option<&str>) {
    let cur = chosen(c).and_then(|a| a.uuid).unwrap_or_default();
    let gone = uuid.map(String::from).unwrap_or_else(|| cur.clone());
    let l: Vec<Saved> = list(c).into_iter().filter(|a| a.uuid != gone).collect();
    if gone == cur {
        if c.account.kind == "microsoft" || c.account.name.is_empty() {
            let name = c.nicks.first().cloned().unwrap_or_else(|| "Player".into());
            c.account = Account { kind: "offline".into(), name, uuid: None };
        }
        c.ms_session = String::new();
        c.ms_profile = Account { kind: "microsoft".into(), name: String::new(), uuid: None };
        if let Some(next) = l.first() {
            let acc = c.account.clone();
            choose(c, next);
            c.account = acc;
        }
    }
    put(c, &l);
}
