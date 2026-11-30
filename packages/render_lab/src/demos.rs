//! A package's demonstrations as an enum: `lab::demo_enum!` in its shot
//! module defines `Demo`, its variants in the order the viewer lists them,
//! and their keys (the names of the package's `demos/` files).

/// The enum `$name` of a package's demonstrations, `Variant => "key"` in the
/// order the viewer lists them, with `ALL`, `key`, `of` (a `DemoId`'s
/// demonstration; it panics naming `$what` for one of another package), and
/// `id`.
#[macro_export]
macro_rules! demo_enum {
    ($vis:vis enum $name:ident of $what:literal { $($variant:ident => $key:literal),+ $(,)? }) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        $vis enum $name {
            $($variant),+
        }

        impl $name {
            pub const ALL: [$name; [$($key),+].len()] = [$($name::$variant),+];

            pub fn key(self) -> &'static str {
                match self {
                    $($name::$variant => $key),+
                }
            }

            pub fn of(id: $crate::shot::DemoId) -> $name {
                $name::ALL
                    .into_iter()
                    .find(|d| d.key() == id.key())
                    .unwrap_or_else(|| panic!("{} is not a demonstration of {}", id.key(), $what))
            }

            pub fn id(self) -> $crate::shot::DemoId {
                $crate::shot::DemoId::new(self.key())
            }
        }
    };
}
