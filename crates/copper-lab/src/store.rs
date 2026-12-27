//! Where designs are kept: files in the settings folder of the user, or the storage of the browser.

/// The name of the work that was open last. No name that a user gives begins with a dot.
pub(crate) const LAST: &str = ".last";

/// What a name may have besides letters and digits.
const SIGNS: &str = " -_()+,=";

/// Whether a design can have this name, which is also that of its file.
pub(crate) fn is_name(name: &str) -> bool {
    let fits = |c: char| c.is_alphanumeric() || SIGNS.contains(c) || c == '.';
    !name.is_empty()
        && name.len() <= 100
        && name.trim() == name
        && !name.starts_with('.')
        && !name.ends_with('.')
        && name.chars().all(fits)
}

/// The place, or none: then nothing is kept.
#[derive(Default)]
pub(crate) struct Store {
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) folder: Option<std::path::PathBuf>,
    #[cfg(target_arch = "wasm32")]
    storage: Option<web_sys::Storage>,
}

#[cfg(not(target_arch = "wasm32"))]
impl Store {
    /// The place of this user.
    pub(crate) fn of_user() -> Self {
        let folder = |name: &str| {
            let folder = std::env::var_os(name).filter(|value| !value.is_empty());
            folder.map(std::path::PathBuf::from)
        };
        let settings = folder("APPDATA")
            .or_else(|| folder("XDG_CONFIG_HOME"))
            .or_else(|| folder("HOME").map(|home| home.join(".config")));
        Self {
            folder: settings.map(|settings| settings.join("copper-lab")),
        }
    }

    pub(crate) fn is_there(&self) -> bool {
        self.folder.is_some()
    }

    fn file(&self, name: &str) -> Option<std::path::PathBuf> {
        Some(self.folder.as_ref()?.join(format!("{name}.json")))
    }

    /// The names of the kept designs in order.
    pub(crate) fn names(&self) -> Vec<String> {
        let files = self.folder.as_ref().and_then(|f| f.read_dir().ok());
        let files = files.into_iter().flatten().flatten();
        let names = files.filter_map(|file| {
            let name = file.file_name().into_string().ok()?;
            Some(name.strip_suffix(".json")?.to_owned())
        });
        sorted(names)
    }

    pub(crate) fn read(&self, name: &str) -> Option<String> {
        std::fs::read_to_string(self.file(name)?).ok()
    }

    /// Keeps a text, in the place of another one of that name.
    ///
    /// # Errors
    ///
    /// Why it is not kept.
    pub(crate) fn write(&self, name: &str, text: &str) -> Result<(), String> {
        let (Some(folder), Some(file)) = (&self.folder, self.file(name)) else {
            return Err("There is no folder for designs.".to_owned());
        };
        std::fs::create_dir_all(folder)
            .and_then(|()| std::fs::write(file, text))
            .map_err(|e| e.to_string())
    }

    pub(crate) fn remove(&self, name: &str) {
        if let Some(file) = self.file(name) {
            // One that is gone already is what was asked for, and one that stays is still in the list.
            let _ = std::fs::remove_file(file);
        }
    }
}

/// Before the names of designs among what other pages keep.
#[cfg(target_arch = "wasm32")]
const PREFIX: &str = "copper-lab/";

#[cfg(target_arch = "wasm32")]
impl Store {
    /// The place of this browser. A page in a closed frame has none.
    pub(crate) fn of_user() -> Self {
        let storage = web_sys::window().and_then(|window| window.local_storage().ok());
        Self {
            storage: storage.flatten(),
        }
    }

    pub(crate) fn is_there(&self) -> bool {
        self.storage.is_some()
    }

    /// The names of the kept designs in order.
    pub(crate) fn names(&self) -> Vec<String> {
        let Some(storage) = &self.storage else {
            return Vec::new();
        };
        let keys = (0..storage.length().unwrap_or(0)).filter_map(|i| storage.key(i).ok()?);
        sorted(keys.filter_map(|key| Some(key.strip_prefix(PREFIX)?.to_owned())))
    }

    pub(crate) fn read(&self, name: &str) -> Option<String> {
        let storage = self.storage.as_ref()?;
        storage.get_item(&format!("{PREFIX}{name}")).ok()?
    }

    /// Keeps a text, in the place of another one of that name.
    ///
    /// # Errors
    ///
    /// Why it is not kept.
    pub(crate) fn write(&self, name: &str, text: &str) -> Result<(), String> {
        let storage = self.storage.as_ref();
        let storage = storage.ok_or("This page cannot keep designs.")?;
        storage
            .set_item(&format!("{PREFIX}{name}"), text)
            .map_err(|_| "The browser has no room left for it.".to_owned())
    }

    pub(crate) fn remove(&self, name: &str) {
        if let Some(storage) = &self.storage {
            // One that is gone already is what was asked for, and one that stays is still in the list.
            let _ = storage.remove_item(&format!("{PREFIX}{name}"));
        }
    }
}

fn sorted(names: impl Iterator<Item = String>) -> Vec<String> {
    let mut names: Vec<_> = names.filter(|name| is_name(name)).collect();
    names.sort_by_key(|name| name.to_lowercase());
    names
}
