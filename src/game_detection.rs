use std::{collections::HashMap, fmt::Debug, path::PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::game::{GlacierGame, StorePlatform};

#[cfg(feature = "rune")]
pub fn rune_module() -> Result<rune::Module, rune::ContextError> {
	let mut module = rune::Module::with_crate_item("glacier_commons", ["game_detection"])?;

	module.function_meta(detect_installs__meta)?;
	module.ty::<GameInstall>()?;
	module.ty::<GameDetectionError>()?;

	Ok(module)
}

#[derive(Error, Debug)]
#[cfg_attr(feature = "rune", derive(better_rune_derive::Any))]
#[cfg_attr(feature = "rune", rune(item = ::glacier_commons::game_detection))]
#[cfg_attr(feature = "rune", rune_derive(DISPLAY_FMT, DEBUG_FMT))]
pub enum GameDetectionError {
	#[error("Couldn't get environment variable {0}: {1}")]
	EnvVar(String, std::env::VarError),

	#[error("IO error for {0}: {1}")]
	Io(String, std::io::Error),

	#[error("JSON deserialisation error for {0}: {1}")]
	JsonDeserialisation(String, serde_json::Error),

	#[error("VDF deserialisation error for {0}: {1}")]
	VdfDeserialisation(String, Box<keyvalues_serde::Error>),

	#[error("Missing field {0}")]
	MissingField(String),

	#[error("Value {0} was not type {1}")]
	IncorrectType(String, String)
}

#[derive(Deserialize)]
struct SteamLibraryFolder {
	path: String,
	apps: HashMap<String, String>
}

#[cfg_attr(feature = "specta", derive(specta::Type))]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "rune", derive(better_rune_derive::Any))]
#[cfg_attr(feature = "rune", rune(item = ::glacier_commons::game_detection))]
#[cfg_attr(feature = "rune", rune_derive(DEBUG_FMT, PARTIAL_EQ, EQ, CLONE))]
#[cfg_attr(feature = "rune", rune(install_with = Self::rune_install))]
#[cfg_attr(feature = "rune", rune(constructor_fn = Self::rune_construct))]
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub struct GameInstall {
	#[cfg_attr(feature = "rune", rune(get, set))]
	pub version: GlacierGame,

	#[cfg_attr(feature = "rune", rune(get, set))]
	pub platform: StorePlatform,

	pub path: PathBuf
}

#[cfg(feature = "rune")]
impl GameInstall {
	fn rune_construct(version: GlacierGame, platform: StorePlatform, path: String) -> Self {
		Self {
			version,
			platform,
			path: PathBuf::from(path)
		}
	}

	fn rune_install(module: &mut rune::Module) -> Result<(), rune::ContextError> {
		module.field_function(&rune::runtime::Protocol::GET, "path", |s: &Self| {
			s.path.to_string_lossy().to_string()
		})?;

		module.field_function(&rune::runtime::Protocol::SET, "path", |s: &mut Self, value: String| {
			s.path = PathBuf::from(value);
		})?;

		Ok(())
	}
}

#[cfg_attr(feature = "rune", rune::function(keep))]
pub fn detect_installs() -> Result<Vec<GameInstall>, GameDetectionError> {
	detection::detect_installs()
}

#[cfg(target_os = "windows")]
mod detection {
	use std::{
		collections::HashMap,
		fs,
		io::Read,
		os::windows::process::CommandExt,
		path::{Path, PathBuf},
		process::{Command, Stdio}
	};

	use itertools::Itertools;
	use registry::{Data, Hive, Security};
	use serde_json::Value;
	use tryvial::try_fn;
	use wait_timeout::ChildExt;

	use crate::game::GlacierGame;

	use super::{GameDetectionError, GameInstall, SteamLibraryFolder, StorePlatform};

	#[try_fn]
	pub fn detect_installs() -> Result<Vec<GameInstall>, GameDetectionError> {
		let legendary_installed_paths = [
			Path::new(&std::env::var("USERPROFILE").map_err(|x| GameDetectionError::EnvVar("USERPROFILE".into(), x))?)
				.join(".config")
				.join("legendary")
				.join("installed.json"),
			Path::new(&std::env::var("APPDATA").map_err(|x| GameDetectionError::EnvVar("APPDATA".into(), x))?)
				.join("heroic")
				.join("legendaryConfig")
				.join("legendary")
				.join("installed.json")
		];

		let mut check_paths = vec![];

		// Legendary installs
		for legendary_installed_path in legendary_installed_paths {
			if legendary_installed_path.exists() {
				let legendary_installed_data: Value = serde_json::from_slice(
					&fs::read(&legendary_installed_path)
						.map_err(|x| GameDetectionError::Io(legendary_installed_path.to_string_lossy().into(), x))?
				)
				.map_err(|x| {
					GameDetectionError::JsonDeserialisation(legendary_installed_path.to_string_lossy().into(), x)
				})?;

				// H3
				if let Some(data) = legendary_installed_data.get("Eider") {
					check_paths.push((
						PathBuf::from(
							data.get("install_path")
								.ok_or_else(|| GameDetectionError::MissingField("install_path".into()))?
								.as_str()
								.ok_or_else(|| {
									GameDetectionError::IncorrectType("install_path".into(), "string".into())
								})?
						),
						StorePlatform::Epic
					));
				}

				// H1
				if let Some(data) = legendary_installed_data.get("Barbet") {
					check_paths.push((
						PathBuf::from(
							data.get("install_path")
								.ok_or_else(|| GameDetectionError::MissingField("install_path".into()))?
								.as_str()
								.ok_or_else(|| {
									GameDetectionError::IncorrectType("install_path".into(), "string".into())
								})?
						),
						StorePlatform::Epic
					));
				}

				// First Light
				if let Some(data) = legendary_installed_data.get("6454af35a8234d5891a5159ad0a4f8bb") {
					check_paths.push((
						PathBuf::from(
							data.get("install_path")
								.ok_or_else(|| GameDetectionError::MissingField("install_path".into()))?
								.as_str()
								.ok_or_else(|| {
									GameDetectionError::IncorrectType("install_path".into(), "string".into())
								})?
						),
						StorePlatform::Epic
					));
				}
			}
		}

		// EGL (legacy) installs
		if let Ok(hive) = Hive::CurrentUser.open(r#"Software\Epic Games\EOS"#, Security::Read) {
			match hive.value("ModSdkMetadataDir") {
				Ok(Data::String(d)) => {
					if let Ok(entries) = fs::read_dir(d.to_string_lossy()) {
						for entry in entries
							.filter_map(|x| x.ok())
							.filter(|x| x.file_type().ok().map(|x| x.is_file()).unwrap_or(false))
						{
							if let Ok(manifest_data) = serde_json::from_slice::<Value>(
								&fs::read(entry.path())
									.map_err(|x| GameDetectionError::Io(entry.path().to_string_lossy().into(), x))?
							) {
								// H3
								if manifest_data
									.get("AppName")
									.ok_or_else(|| GameDetectionError::MissingField("AppName".into()))?
									.as_str()
									.ok_or_else(|| {
										GameDetectionError::IncorrectType("AppName".into(), "string".into())
									})?
									== "Eider"
								{
									check_paths.push((
										PathBuf::from(
											manifest_data
												.get("InstallLocation")
												.ok_or_else(|| {
													GameDetectionError::MissingField("InstallLocation".into())
												})?
												.as_str()
												.ok_or_else(|| {
													GameDetectionError::IncorrectType(
														"InstallLocation".into(),
														"string".into()
													)
												})?
										),
										StorePlatform::Epic
									));
								}

								// H1
								if manifest_data
									.get("AppName")
									.ok_or_else(|| GameDetectionError::MissingField("AppName".into()))?
									.as_str()
									.ok_or_else(|| {
										GameDetectionError::IncorrectType("AppName".into(), "string".into())
									})?
									== "Barbet"
								{
									check_paths.push((
										PathBuf::from(
											manifest_data
												.get("InstallLocation")
												.ok_or_else(|| {
													GameDetectionError::MissingField("InstallLocation".into())
												})?
												.as_str()
												.ok_or_else(|| {
													GameDetectionError::IncorrectType(
														"InstallLocation".into(),
														"string".into()
													)
												})?
										),
										StorePlatform::Epic
									));
								}

								// First Light
								if manifest_data
									.get("AppName")
									.ok_or_else(|| GameDetectionError::MissingField("AppName".into()))?
									.as_str()
									.ok_or_else(|| {
										GameDetectionError::IncorrectType("AppName".into(), "string".into())
									})?
									== "6454af35a8234d5891a5159ad0a4f8bb"
								{
									check_paths.push((
										PathBuf::from(
											manifest_data
												.get("InstallLocation")
												.ok_or_else(|| {
													GameDetectionError::MissingField("InstallLocation".into())
												})?
												.as_str()
												.ok_or_else(|| {
													GameDetectionError::IncorrectType(
														"InstallLocation".into(),
														"string".into()
													)
												})?
										),
										StorePlatform::Epic
									));
								}
							}
						}
					}
				}

				Ok(_) => Err(GameDetectionError::IncorrectType(
					"ModSdkMetadataDir".into(),
					"string".into()
				))?,

				Err(_) => {}
			}
		}

		// EGL (new) installs
		if let Ok(hive) = Hive::CurrentUser.open(r#"Software\Epic Games\EpicGamesLauncher"#, Security::Read) {
			match hive.value("AppDataPath") {
				Ok(Data::String(d)) => {
					let installs_path = PathBuf::from(d.to_string_lossy()).join("installations.jsonl");

					if installs_path.exists() {
						let installs_data = fs::read_to_string(&installs_path)
							.map_err(|x| GameDetectionError::Io(installs_path.to_string_lossy().into(), x))?;

						'outer: for check in ["Eider", "Barbet", "6454af35a8234d5891a5159ad0a4f8bb"] {
							for line in installs_data.lines().rev() {
								if let Ok(install_data) = serde_json::from_str::<Value>(line)
									&& let Some(app_id) = install_data.get("artifactId")
								{
									let app_id = app_id.as_str().ok_or_else(|| {
										GameDetectionError::IncorrectType("artifactId".into(), "string".into())
									})?;

									if app_id == check
										&& let Some(dir) = install_data.get("dir")
									{
										check_paths.push((
											PathBuf::from(dir.as_str().ok_or_else(|| {
												GameDetectionError::IncorrectType("dir".into(), "string".into())
											})?),
											StorePlatform::Epic
										));
										continue 'outer;
									}
								}
							}
						}
					}
				}

				Ok(_) => Err(GameDetectionError::IncorrectType("AppDataPath".into(), "string".into()))?,

				Err(_) => {}
			}
		}

		// Steam installs
		if let Ok(hive) = Hive::CurrentUser.open(r#"Software\Valve\Steam"#, Security::Read) {
			match hive.value("SteamPath") {
				Ok(Data::String(d)) => {
					let libraryfolders_path = if Path::new(&d.to_string_lossy())
						.join("config")
						.join("libraryfolders.vdf")
						.exists()
					{
						Path::new(&d.to_string_lossy())
							.join("config")
							.join("libraryfolders.vdf")
					} else {
						Path::new(&d.to_string_lossy())
							.join("steamapps")
							.join("libraryfolders.vdf")
					};

					if let Ok(s) = fs::read_to_string(&libraryfolders_path) {
						let folders: HashMap<String, SteamLibraryFolder> =
							keyvalues_serde::from_str(&s).map_err(|x| {
								GameDetectionError::VdfDeserialisation(
									libraryfolders_path.to_string_lossy().into(),
									x.into()
								)
							})?;

						for folder in folders.values() {
							// H1, H1 free trial
							check_paths.push((
								PathBuf::from(&folder.path)
									.join("steamapps")
									.join("common")
									.join("HITMAN™"),
								StorePlatform::Steam
							));

							// H2
							check_paths.push((
								PathBuf::from(&folder.path)
									.join("steamapps")
									.join("common")
									.join("HITMAN2"),
								StorePlatform::Steam
							));

							// H3, H3 demo
							check_paths.push((
								PathBuf::from(&folder.path)
									.join("steamapps")
									.join("common")
									.join("HITMAN 3"),
								StorePlatform::Steam
							));

							// First Light
							check_paths.push((
								PathBuf::from(&folder.path)
									.join("steamapps")
									.join("common")
									.join("007 First Light"),
								StorePlatform::Steam
							));
						}
					};
				}

				Ok(_) => Err(GameDetectionError::IncorrectType("SteamPath".into(), "string".into()))?,

				Err(_) => {}
			}
		}

		// Microsoft install of H3
		if let Ok(mut child) = Command::new("powershell")
			.args([
				"-NoProfile",
				"-NonInteractive",
				"-Command",
				"Get-AppxPackage -Name IOInteractiveAS.PC-HITMAN3-BaseGame"
			])
			.creation_flags(0x08000000) // CREATE_NO_WINDOW
			.stdout(Stdio::piped())
			.spawn()
		{
			match child.wait_timeout(std::time::Duration::from_secs(5)) {
				Ok(Some(status)) => {
					if status.success() {
						let mut out = vec![];
						if let Some(mut stdout) = child.stdout.take() {
							stdout.read_to_end(&mut out).unwrap();
						}

						if let Some(line) = String::from_utf8_lossy(&out)
							.lines()
							.find(|x| x.starts_with("InstallLocation"))
						{
							let path = line.split(':').skip(1).collect::<Vec<_>>().join(":");

							check_paths.push((
								fs::read_link(path.trim())
									.map_err(|x| GameDetectionError::Io(path.trim().into(), x))?,
								StorePlatform::Microsoft
							));
						}
					}
				}

				_ => {
					let _ = child.kill();
					let _ = child.wait();
				}
			}
		}

		// GOG install of H1
		if let Ok(hive) = Hive::LocalMachine.open(r#"Software\WOW6432Node\GOG.com\Games\1545448592"#, Security::Read) {
			match hive.value("path") {
				Ok(Data::String(d)) => {
					check_paths.push((PathBuf::from(&d.to_string_lossy()), StorePlatform::GOG));
				}

				_ => Err(GameDetectionError::IncorrectType("path".into(), "string".into()))?
			}
		}

		let mut game_installs = vec![];

		for (path, platform) in check_paths {
			// Game folder has Retail
			let subfolder_retail = path.join("Retail").is_dir();

			if subfolder_retail {
				game_installs.push(GameInstall {
					path: path.join("Retail"),
					platform,
					version: if path.join("Retail").join("HITMAN3.exe").is_file() {
						GlacierGame::H3
					} else if path.join("Retail").join("HITMAN2.exe").is_file() {
						GlacierGame::H2
					} else if path.join("Retail").join("HITMAN.exe").is_file() {
						GlacierGame::H1
					} else if path.join("Retail").join("007FirstLight.exe").is_file() {
						GlacierGame::FL
					} else {
						panic!("Unknown game added to check paths");
					}
				});
			}
		}

		game_installs
			.into_iter()
			.unique_by(|x| x.path.to_owned())
			.sorted_unstable_by_key(|x| x.version)
			.collect()
	}
}

#[cfg(target_os = "linux")]
mod detection {
	use std::collections::HashMap;
	use std::{fs, path::PathBuf};

	use itertools::Itertools;
	use serde_json::Value;
	use tryvial::try_fn;

	use crate::game::GlacierGame;

	use super::{GameDetectionError, GameInstall, SteamLibraryFolder, StorePlatform};

	#[try_fn]
	pub fn detect_installs() -> Result<Vec<GameInstall>, GameDetectionError> {
		let mut check_paths = vec![];

		// Legendary installs
		if let Some(home_dir) = home::home_dir() {
			for legendary_installed_path in [
				home_dir.join(".config/legendary/installed.json"),
				home_dir.join(".config/heroic/legendaryConfig/legendary/installed.json"),
				home_dir.join(
					".var/app/com.heroicgameslauncher.hgl/config/heroic/legendaryConfig/legendary/installed.json"
				)
			] {
				if legendary_installed_path.exists() {
					let legendary_installed_data: Value =
						serde_json::from_slice(&fs::read(&legendary_installed_path).map_err(|x| {
							GameDetectionError::Io(legendary_installed_path.to_string_lossy().into(), x)
						})?)
						.map_err(|x| {
							GameDetectionError::JsonDeserialisation(
								legendary_installed_path.to_string_lossy().into(),
								x
							)
						})?;

					// H3
					if let Some(data) = legendary_installed_data.get("Eider") {
						check_paths.push((
							PathBuf::from(
								data.get("install_path")
									.ok_or_else(|| GameDetectionError::MissingField("install_path".into()))?
									.as_str()
									.ok_or_else(|| {
										GameDetectionError::IncorrectType("install_path".into(), "string".into())
									})?
							),
							StorePlatform::Epic
						));
					}

					// H1
					if let Some(data) = legendary_installed_data.get("Barbet") {
						check_paths.push((
							PathBuf::from(
								data.get("install_path")
									.ok_or_else(|| GameDetectionError::MissingField("install_path".into()))?
									.as_str()
									.ok_or_else(|| {
										GameDetectionError::IncorrectType("install_path".into(), "string".into())
									})?
							),
							StorePlatform::Epic
						));
					}

					// First Light
					if let Some(data) = legendary_installed_data.get("6454af35a8234d5891a5159ad0a4f8bb") {
						check_paths.push((
							PathBuf::from(
								data.get("install_path")
									.ok_or_else(|| GameDetectionError::MissingField("install_path".into()))?
									.as_str()
									.ok_or_else(|| {
										GameDetectionError::IncorrectType("install_path".into(), "string".into())
									})?
							),
							StorePlatform::Epic
						));
					}
				}
			}
		}

		// Steam installs
		if let Some(home_dir) = home::home_dir() {
			for steam_path in [
				home_dir.join(".local/share/Steam"),
				home_dir.join(".steam/steam"),
				home_dir.join(".var/app/com.valvesoftware.Steam/.steam/steam")
			] {
				if steam_path.exists() {
					let libraryfolders_path = if steam_path.join("config").join("libraryfolders.vdf").exists() {
						steam_path.join("config").join("libraryfolders.vdf")
					} else {
						steam_path.join("steamapps").join("libraryfolders.vdf")
					};

					if let Ok(s) = fs::read_to_string(&libraryfolders_path) {
						let folders: HashMap<String, SteamLibraryFolder> =
							keyvalues_serde::from_str(&s).map_err(|x| {
								GameDetectionError::VdfDeserialisation(
									libraryfolders_path.to_string_lossy().into(),
									x.into()
								)
							})?;

						for folder in folders.values() {
							// H1, H1 free trial
							check_paths.push((
								PathBuf::from(&folder.path)
									.join("steamapps")
									.join("common")
									.join("HITMAN™"),
								StorePlatform::Steam
							));

							check_paths.push((
								PathBuf::from(&folder.path)
									.join("steamapps")
									.join("common")
									.join("Hitman™"),
								StorePlatform::Steam
							));

							check_paths.push((
								PathBuf::from(&folder.path)
									.join("steamapps")
									.join("common")
									.join("Hitman™")
									.join("share")
									.join("data"),
								StorePlatform::Steam
							));

							// H2
							check_paths.push((
								PathBuf::from(&folder.path)
									.join("steamapps")
									.join("common")
									.join("HITMAN2"),
								StorePlatform::Steam
							));

							// H3, H3 demo
							check_paths.push((
								PathBuf::from(&folder.path)
									.join("steamapps")
									.join("common")
									.join("HITMAN 3"),
								StorePlatform::Steam
							));

							// First Light
							check_paths.push((
								PathBuf::from(&folder.path)
									.join("steamapps")
									.join("common")
									.join("007 First Light"),
								StorePlatform::Steam
							));
						}
					}
				}
			}
		}

		let mut game_installs = vec![];

		for (path, platform) in check_paths {
			let retail_folder = ["Retail", "retail"]
				.iter()
				.map(|folder| path.join(folder))
				.find(|joined_path| joined_path.exists());

			if let Some(retail_folder) = retail_folder {
				let version = if retail_folder.join("HITMAN3.exe").is_file() {
					GlacierGame::H3
				} else if retail_folder.join("HITMAN2.exe").is_file() {
					GlacierGame::H2
				} else if retail_folder.join("HITMAN.exe").is_file() || retail_folder.join("hitman.dll").is_file() {
					GlacierGame::H1
				} else if retail_folder.join("007FirstLight.exe").is_file() {
					GlacierGame::FL
				} else {
					panic!("Unknown game added to check paths");
				};

				game_installs.push(GameInstall {
					path: retail_folder,
					platform,
					version
				});
			}
		}

		game_installs
			.into_iter()
			.unique_by(|x| x.path.to_owned())
			.sorted_unstable_by_key(|x| x.version)
			.collect()
	}
}

#[cfg(target_os = "macos")]
mod detection {
	use std::collections::HashMap;
	use std::{
		fs,
		path::{Path, PathBuf}
	};

	use itertools::Itertools;
	use tryvial::try_fn;

	use crate::game::GlacierGame;

	use super::{GameDetectionError, GameInstall, SteamLibraryFolder, StorePlatform};

	#[try_fn]
	pub fn detect_installs() -> Result<Vec<GameInstall>, GameDetectionError> {
		let mut game_installs = vec![];

		if let Some(home_dir) = home::home_dir() {
			// Steam installs (native)
			for folder in steam_library_folders(&home_dir.join("Library/Application Support/Steam"))? {
				// H3
				let bundle = PathBuf::from(&folder.path)
					.join("steamapps")
					.join("common")
					.join("HITMAN 3")
					.join("Hitman WOA.app");

				if bundle.join("Contents").join("MacOS").join("Hitman WOA").is_file() {
					game_installs.push(GameInstall {
						path: bundle.join("Contents").join("Resources"),
						platform: StorePlatform::Steam,
						version: GlacierGame::H3
					});
				}
			}

			// Steam installs (Windows version, in CrossOver bottles)
			if let Ok(bottles) = fs::read_dir(home_dir.join("Library/Application Support/CrossOver/Bottles")) {
				for bottle in bottles.filter_map(|x| x.ok()).map(|x| x.path()) {
					let steam_paths = registry_steam_path(&bottle)
						.into_iter()
						.chain([r"C:\Program Files (x86)\Steam".to_owned()])
						.filter_map(|x| resolve_windows_path(&bottle, &x))
						.unique();

					for steam_path in steam_paths {
						for folder in steam_library_folders(&steam_path)? {
							let Some(library_path) = resolve_windows_path(&bottle, &folder.path) else {
								continue;
							};

							// H1, H1 free trial, H2, H3, H3 demo, First Light
							for game_folder in ["HITMAN™", "HITMAN2", "HITMAN 3", "007 First Light"] {
								let retail_folder = library_path
									.join("steamapps")
									.join("common")
									.join(game_folder)
									.join("Retail");

								let version = if retail_folder.join("HITMAN3.exe").is_file() {
									GlacierGame::H3
								} else if retail_folder.join("HITMAN2.exe").is_file() {
									GlacierGame::H2
								} else if retail_folder.join("HITMAN.exe").is_file() {
									GlacierGame::H1
								} else if retail_folder.join("007FirstLight.exe").is_file() {
									GlacierGame::FL
								} else {
									// Not installed, or still downloading
									continue;
								};

								game_installs.push(GameInstall {
									path: retail_folder,
									platform: StorePlatform::Steam,
									version
								});
							}
						}
					}
				}
			}
		}

		game_installs
			.into_iter()
			.unique_by(|x| x.path.to_owned())
			.sorted_unstable_by_key(|x| x.version)
			.collect()
	}

	/// Reads the library folders of the Steam installation at the given path, if there is one.
	#[try_fn]
	fn steam_library_folders(steam_path: &Path) -> Result<Vec<SteamLibraryFolder>, GameDetectionError> {
		let libraryfolders_path = if steam_path.join("config").join("libraryfolders.vdf").exists() {
			steam_path.join("config").join("libraryfolders.vdf")
		} else {
			steam_path.join("steamapps").join("libraryfolders.vdf")
		};

		if let Ok(s) = fs::read_to_string(&libraryfolders_path) {
			keyvalues_serde::from_str::<HashMap<String, SteamLibraryFolder>>(&s)
				.map_err(|x| {
					GameDetectionError::VdfDeserialisation(libraryfolders_path.to_string_lossy().into(), x.into())
				})?
				.into_values()
				.collect()
		} else {
			vec![]
		}
	}

	/// Reads the Windows path that Steam is installed at from the registry of a CrossOver bottle.
	fn registry_steam_path(bottle: &Path) -> Option<String> {
		let registry = fs::read(bottle.join("user.reg")).ok()?;

		String::from_utf8_lossy(&registry)
			.lines()
			.skip_while(|x| !x.to_ascii_lowercase().starts_with(r"[software\\valve\\steam]"))
			.skip(1)
			.take_while(|x| !x.starts_with('['))
			.find_map(|x| x.strip_prefix(r#""SteamPath"=""#)?.strip_suffix('"'))
			.map(|x| x.replace(r"\\", r"\"))
	}

	/// Translates a Windows path inside a CrossOver bottle to the path it has on the host.
	fn resolve_windows_path(bottle: &Path, windows_path: &str) -> Option<PathBuf> {
		let (drive, rest) = windows_path.split_once(':')?;

		let mut resolved = bottle
			.join("dosdevices")
			.join(format!("{}:", drive.to_ascii_lowercase()));

		for component in rest.split(['\\', '/']).filter(|x| !x.is_empty()) {
			let direct = resolved.join(component);

			resolved = if direct.exists() {
				direct
			} else {
				// Windows paths are case-insensitive, but the volume the bottle is on might not be!
				fs::read_dir(&resolved)
					.ok()?
					.filter_map(|x| x.ok())
					.find(|x| x.file_name().to_string_lossy().to_lowercase() == component.to_lowercase())?
					.path()
			};
		}

		// Follows the drive's symlink, and gives the path its real casing
		fs::canonicalize(resolved).ok()
	}
}

#[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
compile_error!("Game detection feature is enabled, but does not work on this platform!");
