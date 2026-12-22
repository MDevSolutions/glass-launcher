//! All launcher paths. Everything lives in the `data` folder next to the .exe (the launcher is fully portable).
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Paths {
    pub root: PathBuf,
    pub data: PathBuf,
    pub config: PathBuf,
    pub instances: PathBuf,
    pub runtime: PathBuf,
    pub minecraft: PathBuf,
    pub versions: PathBuf,
    pub libraries: PathBuf,
    pub assets: PathBuf,
    pub natives: PathBuf,
    pub cache: PathBuf,
    pub tmp: PathBuf,
    pub logs: PathBuf,
    pub webview: PathBuf,
}

impl Paths {
    pub fn new(root: &Path) -> Self {
        let data = root.join("data");
        let minecraft = data.join("minecraft");
        Paths {
            root: root.to_path_buf(),
            config: data.join("config.json"),
            instances: data.join("instances"),
            runtime: data.join("runtime"),
            versions: minecraft.join("versions"),
            libraries: minecraft.join("libraries"),
            assets: minecraft.join("assets"),
            natives: minecraft.join("natives"),
            cache: data.join("cache"),
            tmp: data.join("tmp"),
            logs: data.join("logs"),
            webview: data.join("webview2"),
            minecraft,
            data,
        }
    }

    /// The folder next to the executable (or the one given by GLASS_PORTABLE_ROOT, used in tests).
    pub fn detect() -> Self {
        if let Ok(r) = std::env::var("GLASS_PORTABLE_ROOT") {
            return Self::new(Path::new(&r));
        }
        let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
        Self::new(exe.parent().unwrap_or(Path::new(".")))
    }

    pub fn ensure(&self) -> std::io::Result<()> {
        for d in [
            &self.data, &self.instances, &self.runtime, &self.minecraft, &self.versions, &self.libraries,
            &self.assets, &self.natives, &self.cache, &self.tmp, &self.logs,
        ] {
            std::fs::create_dir_all(d)?;
        }
        #[cfg(feature = "pocket")]
        std::fs::create_dir_all(&self.webview)?;
        Ok(())
    }

    pub fn instance_dir(&self, id: &str) -> PathBuf {
        self.instances.join(id)
    }
    pub fn game_dir(&self, id: &str) -> PathBuf {
        self.instances.join(id).join("game")
    }
}
