pub mod game;
pub mod hash_list;
pub mod metadata;
pub mod rpkg_tool;

#[cfg(feature = "game-detection")]
pub mod game_detection;

#[cfg(feature = "rune")]
pub fn rune_install(ctx: &mut rune::Context, allow_dangerous: bool) -> Result<(), rune::ContextError> {
	ctx.install(game::rune_module()?)?;
	ctx.install(metadata::rune_module()?)?;
	ctx.install(rpkg_tool::rune_module()?)?;
	ctx.install(hash_list::rune_module()?)?;

	#[cfg(feature = "game-detection")]
	if allow_dangerous {
		ctx.install(game_detection::rune_module()?)?;
	}

	Ok(())
}

#[doc(hidden)]
pub mod __priv {

	#[cfg(feature = "macros")]
	pub use lhash::md5 as const_md5;
}

/// Generates a static variable that uses `static_init` on non-Wasm targets (for better performance) and `LazyLock` on Wasm (where `static_init` is unsuppported).
macro_rules! global {
    ($(#[$meta:meta])* $vis:vis static $name:ident: $ty:ty = $init:expr;) => {
        #[cfg(not(target_family = "wasm"))]
		$(#[$meta])*
        #[static_init::dynamic]
        $vis static $name: $ty = $init;

        #[cfg(target_family = "wasm")]
		$(#[$meta])*
        $vis static $name: std::sync::LazyLock<$ty> = std::sync::LazyLock::new(|| $init);
    };
}

pub(crate) use global;
