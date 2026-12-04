Name:           aero-browser
Version:        0.1.0
Release:        1%{?dist}
Summary:        Pure-Rust multi-process privacy-first web browser
License:        MIT

%description
Aero Browser built in 100% Rust with Brave-grade Shields, Chrome DevTools/CDP, and Firefox-style Containers/Reader Mode.

%install
install -Dm755 target/release/aero %{buildroot}%{_bindir}/aero
install -Dm644 packaging/linux/policies.json %{buildroot}%{_sysconfdir}/aero/policies.json

%files
%{_bindir}/aero
%config(noreplace) %{_sysconfdir}/aero/policies.json
