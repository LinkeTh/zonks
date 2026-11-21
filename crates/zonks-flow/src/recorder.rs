//! The attribution recorder (feature `attribution`, `crate::attribution`):
//! what the measurement keeps is held in a [`Recorded`]. With the feature a
//! `Recorded` holds its value and runs the code that records into it; without,
//! it holds nothing and its methods are empty `#[inline]` functions, so the
//! recording code is type-checked in both builds but compiled away without
//! the feature, and call sites carry no `cfg`. Recording never changes a
//! layout.
use std::fmt;

#[cfg(feature = "attribution")]
type Inner<T> = T;
#[cfg(not(feature = "attribution"))]
type Inner<T> = std::marker::PhantomData<T>;

/// Whether this build records attribution (feature `attribution`): the
/// selection then has every solve validated where it is built, so a failed
/// candidate's record keeps its outcome (`select::Unchecked`).
pub(crate) const RECORDING: bool = cfg!(feature = "attribution");

/// A value kept only for attribution.
pub(crate) struct Recorded<T>(Inner<T>);

impl<T> Recorded<T> {
    /// The value `make` builds (not built without the feature).
    #[inline]
    #[cfg_attr(not(feature = "attribution"), expect(unused_variables))]
    pub(crate) fn new(make: impl FnOnce() -> T) -> Self {
        #[cfg(feature = "attribution")]
        return Self(make());
        #[cfg(not(feature = "attribution"))]
        Self(std::marker::PhantomData)
    }

    /// Records into the value.
    #[inline]
    #[cfg_attr(not(feature = "attribution"), expect(unused_variables))]
    pub(crate) fn with(&mut self, record: impl FnOnce(&mut T)) {
        #[cfg(feature = "attribution")]
        record(&mut self.0);
    }

    /// Reads the value.
    #[inline]
    #[cfg_attr(not(feature = "attribution"), expect(unused_variables))]
    pub(crate) fn read(&self, read: impl FnOnce(&T)) {
        #[cfg(feature = "attribution")]
        read(&self.0);
    }

    /// The value; `None` without the feature (code that runs only with the
    /// feature, inside a recording closure, may rely on it).
    #[inline]
    pub(crate) fn get(&self) -> Option<&T> {
        #[cfg(feature = "attribution")]
        return Some(&self.0);
        #[cfg(not(feature = "attribution"))]
        None
    }

    /// The value, mutably; `None` without the feature.
    #[inline]
    pub(crate) fn get_mut(&mut self) -> Option<&mut T> {
        #[cfg(feature = "attribution")]
        return Some(&mut self.0);
        #[cfg(not(feature = "attribution"))]
        None
    }

    /// The value, moved into what `map` builds.
    #[inline]
    #[cfg_attr(not(feature = "attribution"), expect(unused_variables))]
    pub(crate) fn map<U>(self, map: impl FnOnce(T) -> U) -> Recorded<U> {
        #[cfg(feature = "attribution")]
        return Recorded(map(self.0));
        #[cfg(not(feature = "attribution"))]
        Recorded(std::marker::PhantomData)
    }

    /// The value (the feature's public results).
    #[cfg(feature = "attribution")]
    pub(crate) fn into_inner(self) -> T {
        self.0
    }
}

impl<T: Default> Default for Recorded<T> {
    #[inline]
    fn default() -> Self {
        Self::new(T::default)
    }
}

impl<T: Clone> Clone for Recorded<T> {
    #[inline]
    // Without the feature the value is a `PhantomData` (`Copy`).
    #[cfg_attr(not(feature = "attribution"), expect(clippy::clone_on_copy))]
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T: fmt::Debug> fmt::Debug for Recorded<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl<T: PartialEq> PartialEq for Recorded<T> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

/// When a timed phase started (nothing without the feature: no clock is
/// read).
#[derive(Clone, Copy)]
pub(crate) struct Stamp(#[cfg(feature = "attribution")] std::time::Instant);

impl Stamp {
    #[inline]
    pub(crate) fn now() -> Self {
        Self(
            #[cfg(feature = "attribution")]
            std::time::Instant::now(),
        )
    }

    /// Milliseconds since the stamp (0 without the feature, where nothing
    /// reads it).
    #[inline]
    pub(crate) fn elapsed_ms(self) -> f64 {
        #[cfg(feature = "attribution")]
        return self.0.elapsed().as_secs_f64() * 1e3;
        #[cfg(not(feature = "attribution"))]
        0.0
    }
}
