//! Weryfikacja instancji przed uruchomieniem (i na żądanie): Java → Minecraft → loader → mody.
use std::path::PathBuf;

use crate::ctx::Ctx;
use crate::curseforge::CurseForge;
use crate::error::Result;
use crate::files::Mode;
use crate::modpack::{self, PackFailure};
use crate::mojang::{self, Prepared};
use crate::store::{Instance, Store};
use crate::{java, linfo, loaders, lwarn};

pub struct Outcome {
    pub instance: Instance,
    pub prepared: Prepared,
    pub java_exe: PathBuf,
    pub failures: Vec<PackFailure>,
    pub checked: usize,
    pub repaired: usize,
    pub notes: Vec<String>,
}

/// Sprawdza wszystkie pliki potrzebne do uruchomienia i naprawia to, co się da.
/// Działa offline, gdy wszystko jest w porządku (brak zapytań do sieci poza ewentualną naprawą).
pub async fn verify_instance(ctx: &Ctx, store: &Store, id: &str) -> Result<Outcome> {
    let mut inst = store.get_instance(id)?;
    let v = modpack::verifier(ctx);
    let game_dir = ctx.paths.game_dir(id);
    let mut notes: Vec<String> = vec![];
    let (mut checked, mut repaired) = (0usize, 0usize);
    linfo!("Weryfikacja plików „{}” (Minecraft {}, wersja {})…", inst.name, inst.mc_version, inst.version_id);

    // 1. Java
    ctx.report(0.0, "Sprawdzanie Javy…");
    let (java_exe, java_fixed) = java::verify_java(&ctx.sub(0.0, 0.08), inst.java_major).await?;
    checked += 1;
    if java_fixed {
        repaired += 1;
        notes.push(format!("Zainstalowano ponownie Javę {}.", java::normalize_major(inst.java_major)));
    }
    ctx.check()?;

    // 2. loader (brak opisu wersji → instalacja)
    let version_json = ctx.paths.versions.join(&inst.version_id).join(format!("{}.json", inst.version_id));
    if let Some(l) = inst.loader.clone() {
        if !version_json.exists() {
            lwarn!("Brakuje opisu wersji {} – instaluję loader {} {}.", inst.version_id, l.kind, l.version);
            ctx.report(0.08, "Odtwarzanie loadera…");
            inst.version_id = loaders::install_loader(&ctx.sub(0.08, 0.3), &v, &l.kind, &l.version, &inst.mc_version, &java_exe, false).await?;
            repaired += 1;
            notes.push(format!("Odtworzono loader {} {}.", l.kind, l.version));
        }
    }
    ctx.check()?;

    // 3. Minecraft + biblioteki + zasoby (cała ścieżka dziedziczenia, z SHA1)
    let mut prepared = mojang::ensure_version(&ctx.sub(0.3, 0.8), &v, &inst.version_id, Mode::Verify).await?;
    checked += prepared.stats.total;
    repaired += prepared.stats.repaired + prepared.stats.downloaded;
    if prepared.stats.repaired + prepared.stats.downloaded > 0 {
        notes.push(format!("Naprawiono pliki Minecrafta: {}.", prepared.stats.repaired + prepared.stats.downloaded));
    }

    // 4. pliki generowane przez instalator loadera (np. patchowane jary Forge/NeoForge)
    if !prepared.generated_missing.is_empty() {
        if let Some(l) = inst.loader.clone().filter(|l| l.kind == "forge" || l.kind == "neoforge") {
            lwarn!("Brakuje {} plików generowanych przez instalator loadera – uruchamiam go ponownie.", prepared.generated_missing.len());
            ctx.report(0.8, "Naprawa loadera…");
            inst.version_id = loaders::install_loader(&ctx.sub(0.8, 0.9), &v, &l.kind, &l.version, &inst.mc_version, &java_exe, true).await?;
            prepared = mojang::ensure_version(&ctx.sub(0.9, 0.92), &v, &inst.version_id, Mode::Verify).await?;
            repaired += prepared.generated_missing.len().max(1);
            notes.push(format!("Naprawiono loader {} {}.", l.kind, l.version));
        }
        if !prepared.generated_missing.is_empty() {
            for p in &prepared.generated_missing {
                lwarn!("Nadal brakuje pliku: {}", p.display());
            }
            notes.push(format!("Brakuje {} plików loadera, których nie da się pobrać.", prepared.generated_missing.len()));
        }
    }
    ctx.check()?;

    // 5. mody
    let mut failures: Vec<PackFailure> = vec![];
    let mut lock = modpack::load_lock(ctx, id);
    if lock.is_none() {
        if let Some(pack) = modpack::load_legacy_pack(ctx, id) {
            linfo!("Brak pack-lock.json – odtwarzam listę modów z CurseForge ({} pozycji).", pack.len());
            ctx.report(0.92, "Pobieranie listy modów…");
            let cf = CurseForge::new(&store.load_config().curseforge_api_key);
            match modpack::resolve_pack(&ctx.sub(0.92, 0.94), &cf, &pack).await {
                Ok((l, f)) => {
                    modpack::save_lock(ctx, id, &l)?;
                    failures.extend(f);
                    lock = Some(l);
                }
                Err(e) if e.is_cancelled() => return Err(e),
                Err(e) => {
                    lwarn!("Nie można odtworzyć listy modów (offline lub brak klucza API): {}", e.detail());
                    notes.push("Pominięto weryfikację modów – nie udało się pobrać ich listy (sprawdź internet i klucz API).".into());
                }
            }
        }
    }
    if let Some(lock) = &lock {
        let (st, f2) = modpack::sync_pack(&ctx.sub(0.94, 1.0), &v, lock, &game_dir, Mode::Verify).await?;
        checked += st.total;
        repaired += st.repaired + st.downloaded;
        if st.repaired + st.downloaded > 0 {
            notes.push(format!("Naprawiono mody: {}.", st.repaired + st.downloaded));
        }
        failures.extend(f2);
    }
    v.save();

    inst.warnings = failures.len() as u32;
    store.save_instance(&inst)?;
    for f in &failures {
        lwarn!("✗ {} – {}", f.name, f.reason);
    }
    linfo!("Weryfikacja zakończona: sprawdzono {checked} plików, naprawiono {repaired}, problemów: {}.", failures.len());
    ctx.report(1.0, "Pliki w porządku");
    Ok(Outcome { instance: inst, prepared, java_exe, failures, checked, repaired, notes })
}
