@echo off
setlocal
cd /d "%~dp0"
if exist ".deps\cargo\bin\cargo.exe" (
 set "CARGO_HOME=%CD%\.deps\cargo"
 set "RUSTUP_HOME=%CD%\.deps\rustup"
 set "PATH=%CD%\.deps\cargo\bin;%PATH%"
)
cargo build %*
