//! Windows x64 Console host 嘅最小接入驗證；目前未提供完整 Console runtime。

#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
pub mod probe;

#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
mod clients;
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
mod handles;
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
mod objects;
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
mod pending;
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
mod protocol;
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
mod screens;
