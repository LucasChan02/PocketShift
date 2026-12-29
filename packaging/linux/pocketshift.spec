# Packs programs that are already built; formats.sh defines package_version and
# stageroot.
%global debug_package %{nil}
%global __os_install_post %{nil}
%global _build_id_links none

Name:       pocketshift
Version:    %{package_version}
Release:    1
Summary:    Convert video and music for the PlayStation Portable
License:    LicenseRef-Proprietary
URL:        https://github.com/LucasChan02/PocketShift
BuildArch:  x86_64
AutoReqProv: no

# Library names, so that the package installs on Fedora and openSUSE alike.
Requires:   libc.so.6(GLIBC_2.35)(64bit)
Requires:   fontconfig
Requires:   libxkbcommon.so.0()(64bit)
Requires:   libxkbcommon-x11.so.0()(64bit)
Requires:   libwayland-client.so.0()(64bit)
Requires:   libX11.so.6()(64bit)
Requires:   libX11-xcb.so.1()(64bit)
Requires:   libXcursor.so.1()(64bit)
Requires:   libXi.so.6()(64bit)
Recommends: libEGL.so.1()(64bit)
Recommends: libGL.so.1()(64bit)
Recommends: libwayland-egl.so.1()(64bit)
Recommends: libdbus-1.so.3()(64bit)
Recommends: xdg-desktop-portal
Recommends: xdg-utils

%description
A desktop app and command-line program with their own FFmpeg and a font for
Chinese, Japanese and Korean subtitles.

%install
mkdir -p %{buildroot}
cp -a %{stageroot}/. %{buildroot}/

%files
%defattr(-,root,root,-)
/usr/lib/pocketshift
/usr/bin/PocketShift
/usr/bin/pocketshift-cli
/usr/share/applications/pocketshift.desktop
/usr/share/icons/hicolor/*/apps/pocketshift.png
