pub trait Send: std::marker::Send {}
impl<T: std::marker::Send> Send for T {}

pub trait Sync: std::marker::Sync {}
impl<T: std::marker::Sync> Sync for T {}
