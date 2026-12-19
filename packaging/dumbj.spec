# Packages a release build made by scripts/build-rpm.sh, which also makes Source0.
# The binary carries its fonts, icons, themes and keymaps.

%global debug_package %{nil}

Name:           dumbj
Version:        %{dumbj_version}
Release:        %{dumbj_release}%{?dist}
Summary:        Keyboard-first code reading and review editor
# DumbJ, then what the binary is built from (see THIRD_PARTY_LICENSES).
License:        GPL-3.0-or-later AND Apache-2.0 AND BSD-2-Clause AND BSD-3-Clause AND CC0-1.0 AND ISC AND MIT AND MIT-0 AND MPL-2.0 AND OFL-1.1 AND Unicode-3.0 AND Zlib
URL:            https://github.com/cbaumont/DumbJ
Source0:        %{name}-%{version}.tar.gz

BuildRequires:  desktop-file-utils
BuildRequires:  libappstream-glib
Requires:       git
Requires:       hicolor-icon-theme
# Loaded at run time, so not found by rpm's dependency generator: Vulkan with EGL as the
# fallback for drawing, and Wayland or X11 for windows and keys.
# Only 64-bit builds are made.
Requires:       libvulkan.so.1()(64bit)
Requires:       libEGL.so.1()(64bit)
Requires:       libwayland-client.so.0()(64bit)
Requires:       libwayland-egl.so.1()(64bit)
Requires:       libxcb.so.1()(64bit)
Requires:       libxkbcommon.so.0()(64bit)
Requires:       libxkbcommon-x11.so.0()(64bit)

%description
DumbJ is a native, keyboard-first editor for reading and reviewing code, with
IntelliJ IDEA's navigation, look and shortcuts. It is not an IDE.

%prep
%setup -q

%install
install -Dpm 0755 dumbj %{buildroot}%{_bindir}/dumbj
install -Dpm 0644 dumbj.desktop %{buildroot}%{_datadir}/applications/dumbj.desktop
install -Dpm 0644 io.github.cbaumont.DumbJ.metainfo.xml \
    %{buildroot}%{_metainfodir}/io.github.cbaumont.DumbJ.metainfo.xml
mkdir -p %{buildroot}%{_datadir}/icons
cp -pr hicolor %{buildroot}%{_datadir}/icons/

%check
desktop-file-validate %{buildroot}%{_datadir}/applications/dumbj.desktop
appstream-util validate-relax --nonet %{buildroot}%{_metainfodir}/*.metainfo.xml

%files
%license LICENSE THIRD_PARTY_LICENSES
%{_bindir}/dumbj
%{_datadir}/applications/dumbj.desktop
%{_metainfodir}/io.github.cbaumont.DumbJ.metainfo.xml
%{_datadir}/icons/hicolor/*/apps/dumbj.*

%changelog
* Sat Dec 19 2026 cbaumont - 0.1.0-1
- First package
