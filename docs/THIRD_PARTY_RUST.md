# Rust Dependency Notices

This file records third-party Rust crates reachable from the workspace
members in the distributed binary graph (normal and build dependencies;
dev-dependencies excluded). It was generated from `cargo metadata --offline
--locked` and the license files shipped in each crate source. Full retained
texts are in `docs/licenses/rust/`.

License expressions are reproduced as declared by each crate. Where a crate
offers alternatives (`OR`), all shipped notice files are retained; where a
crate requires combined obligations (`AND`), all of them are retained.

This file covers Cargo dependencies only. The statically linked Rust 1.100.1
standard library (`std`/`core`/`alloc`) has separate retained notices under
`docs/licenses/rust-std/` (see [THIRD_PARTY.md](THIRD_PARTY.md)). Windows
binaries also statically link the Microsoft C/C++ runtime, which is licensed
separately by Microsoft under its Visual Studio/redistributable terms.

| Crate | Version | Declared license | Retained notices |
| --- | --- | --- | --- |
| adler2 | 2.0.1 | 0BSD OR MIT OR Apache-2.0 | [adler2-2.0.1.txt](licenses/rust/adler2-2.0.1.txt) (LICENSE-0BSD, LICENSE-APACHE, LICENSE-MIT) |
| aho-corasick | 1.1.5 | Unlicense OR MIT | [aho-corasick-1.1.5.txt](licenses/rust/aho-corasick-1.1.5.txt) (COPYING, LICENSE-MIT, UNLICENSE) |
| anstream | 1.0.1 | MIT OR Apache-2.0 | [anstream-1.0.1.txt](licenses/rust/anstream-1.0.1.txt) (LICENSE-APACHE, LICENSE-MIT) |
| anstyle | 1.0.15 | MIT OR Apache-2.0 | [anstyle-1.0.15.txt](licenses/rust/anstyle-1.0.15.txt) (LICENSE-APACHE, LICENSE-MIT) |
| anstyle-parse | 1.0.1 | MIT OR Apache-2.0 | [anstyle-parse-1.0.1.txt](licenses/rust/anstyle-parse-1.0.1.txt) (LICENSE-APACHE, LICENSE-MIT) |
| anstyle-query | 1.1.6 | MIT OR Apache-2.0 | [anstyle-query-1.1.6.txt](licenses/rust/anstyle-query-1.1.6.txt) (LICENSE-APACHE, LICENSE-MIT) |
| anstyle-wincon | 3.0.12 | MIT OR Apache-2.0 | [anstyle-wincon-3.0.12.txt](licenses/rust/anstyle-wincon-3.0.12.txt) (LICENSE-APACHE, LICENSE-MIT) |
| autocfg | 1.5.2 | Apache-2.0 OR MIT | [autocfg-1.5.2.txt](licenses/rust/autocfg-1.5.2.txt) (LICENSE-APACHE, LICENSE-MIT) |
| aws-lc-rs | 1.20.0 | ISC AND (Apache-2.0 OR ISC) | [aws-lc-rs-1.20.0.txt](licenses/rust/aws-lc-rs-1.20.0.txt) (LICENSE) |
| aws-lc-sys | 0.48.0 | ISC AND (Apache-2.0 OR ISC) AND Apache-2.0 AND MIT AND BSD-3-Clause AND (Apache-2.0 OR ISC OR MIT) AND (Apache-2.0 OR ISC OR MIT-0) | [aws-lc-sys-0.48.0.txt](licenses/rust/aws-lc-sys-0.48.0.txt) (LICENSE, aws-lc/LICENSE, aws-lc/third_party/fiat/LICENSE) |
| base64 | 0.22.1 | MIT OR Apache-2.0 | [base64-0.22.1.txt](licenses/rust/base64-0.22.1.txt) (LICENSE-APACHE, LICENSE-MIT) |
| base64 | 0.23.1 | MIT OR Apache-2.0 | [base64-0.23.1.txt](licenses/rust/base64-0.23.1.txt) (LICENSE-APACHE, LICENSE-MIT) |
| bitflags | 2.13.2 | MIT OR Apache-2.0 | [bitflags-2.13.2.txt](licenses/rust/bitflags-2.13.2.txt) (LICENSE-APACHE, LICENSE-MIT) |
| block-buffer | 0.10.4 | MIT OR Apache-2.0 | [block-buffer-0.10.4.txt](licenses/rust/block-buffer-0.10.4.txt) (LICENSE-APACHE, LICENSE-MIT) |
| bytemuck | 1.25.2 | Zlib OR Apache-2.0 OR MIT | [bytemuck-1.25.2.txt](licenses/rust/bytemuck-1.25.2.txt) (LICENSE-APACHE, LICENSE-MIT, LICENSE-ZLIB) |
| byteorder-lite | 0.1.0 | Unlicense OR MIT | [byteorder-lite-0.1.0.txt](licenses/rust/byteorder-lite-0.1.0.txt) (LICENSE-MIT, UNLICENSE) |
| bytes | 1.12.2 | MIT | [bytes-1.12.2.txt](licenses/rust/bytes-1.12.2.txt) (LICENSE) |
| cc | 1.15.0 | MIT OR Apache-2.0 | [cc-1.15.0.txt](licenses/rust/cc-1.15.0.txt) (LICENSE-APACHE, LICENSE-MIT) |
| cfg-if | 1.0.5 | MIT OR Apache-2.0 | [cfg-if-1.0.5.txt](licenses/rust/cfg-if-1.0.5.txt) (LICENSE-APACHE, LICENSE-MIT) |
| clap | 4.6.10 | MIT OR Apache-2.0 | [clap-4.6.10.txt](licenses/rust/clap-4.6.10.txt) (LICENSE-APACHE, LICENSE-MIT) |
| clap_builder | 4.6.10 | MIT OR Apache-2.0 | [clap_builder-4.6.10.txt](licenses/rust/clap_builder-4.6.10.txt) (LICENSE-APACHE, LICENSE-MIT) |
| clap_derive | 4.6.9 | MIT OR Apache-2.0 | [clap_derive-4.6.9.txt](licenses/rust/clap_derive-4.6.9.txt) (LICENSE-APACHE, LICENSE-MIT) |
| clap_lex | 1.1.2 | MIT OR Apache-2.0 | [clap_lex-1.1.2.txt](licenses/rust/clap_lex-1.1.2.txt) (LICENSE-APACHE, LICENSE-MIT) |
| cmake | 0.1.58 | MIT OR Apache-2.0 | [cmake-0.1.58.txt](licenses/rust/cmake-0.1.58.txt) (LICENSE-APACHE, LICENSE-MIT) |
| colorchoice | 1.0.6 | MIT OR Apache-2.0 | [colorchoice-1.0.6.txt](licenses/rust/colorchoice-1.0.6.txt) (LICENSE-APACHE, LICENSE-MIT) |
| cpufeatures | 0.2.17 | MIT OR Apache-2.0 | [cpufeatures-0.2.17.txt](licenses/rust/cpufeatures-0.2.17.txt) (LICENSE-APACHE, LICENSE-MIT) |
| crc32fast | 1.5.6 | MIT OR Apache-2.0 | [crc32fast-1.5.6.txt](licenses/rust/crc32fast-1.5.6.txt) (LICENSE-APACHE, LICENSE-MIT) |
| crossbeam-deque | 0.8.8 | MIT OR Apache-2.0 | [crossbeam-deque-0.8.8.txt](licenses/rust/crossbeam-deque-0.8.8.txt) (LICENSE-APACHE, LICENSE-MIT) |
| crossbeam-epoch | 0.9.21 | MIT OR Apache-2.0 | [crossbeam-epoch-0.9.21.txt](licenses/rust/crossbeam-epoch-0.9.21.txt) (LICENSE-APACHE, LICENSE-MIT) |
| crossbeam-utils | 0.8.23 | MIT OR Apache-2.0 | [crossbeam-utils-0.8.23.txt](licenses/rust/crossbeam-utils-0.8.23.txt) (LICENSE-APACHE, LICENSE-MIT) |
| crypto-common | 0.1.7 | MIT OR Apache-2.0 | [crypto-common-0.1.7.txt](licenses/rust/crypto-common-0.1.7.txt) (LICENSE-APACHE, LICENSE-MIT) |
| digest | 0.10.7 | MIT OR Apache-2.0 | [digest-0.10.7.txt](licenses/rust/digest-0.10.7.txt) (LICENSE-APACHE, LICENSE-MIT) |
| dunce | 1.0.5 | CC0-1.0 OR MIT-0 OR Apache-2.0 | [dunce-1.0.5.txt](licenses/rust/dunce-1.0.5.txt) (LICENSE) |
| either | 1.19.0 | MIT OR Apache-2.0 | [either-1.19.0.txt](licenses/rust/either-1.19.0.txt) (LICENSE-APACHE, LICENSE-MIT) |
| fdeflate | 0.3.7 | MIT OR Apache-2.0 | [fdeflate-0.3.7.txt](licenses/rust/fdeflate-0.3.7.txt) (LICENSE-APACHE, LICENSE-MIT) |
| find-msvc-tools | 0.1.18 | MIT OR Apache-2.0 | [find-msvc-tools-0.1.18.txt](licenses/rust/find-msvc-tools-0.1.18.txt) (LICENSE-APACHE, LICENSE-MIT) |
| flate2 | 1.1.11 | MIT OR Apache-2.0 | [flate2-1.1.11.txt](licenses/rust/flate2-1.1.11.txt) (LICENSE-APACHE, LICENSE-MIT) |
| generic-array | 0.14.7 | MIT | [generic-array-0.14.7.txt](licenses/rust/generic-array-0.14.7.txt) (LICENSE) |
| getrandom | 0.2.17 | MIT OR Apache-2.0 | [getrandom-0.2.17.txt](licenses/rust/getrandom-0.2.17.txt) (LICENSE-APACHE, LICENSE-MIT) |
| getrandom | 0.4.4 | MIT OR Apache-2.0 | [getrandom-0.4.4.txt](licenses/rust/getrandom-0.4.4.txt) (LICENSE-APACHE, LICENSE-MIT) |
| heck | 0.5.0 | MIT OR Apache-2.0 | [heck-0.5.0.txt](licenses/rust/heck-0.5.0.txt) (LICENSE-APACHE, LICENSE-MIT) |
| http | 1.6.0 | MIT OR Apache-2.0 | [http-1.6.0.txt](licenses/rust/http-1.6.0.txt) (LICENSE-APACHE, LICENSE-MIT) |
| httparse | 1.10.1 | MIT OR Apache-2.0 | [httparse-1.10.1.txt](licenses/rust/httparse-1.10.1.txt) (LICENSE-APACHE, LICENSE-MIT) |
| image | 0.25.10 | MIT OR Apache-2.0 | [image-0.25.10.txt](licenses/rust/image-0.25.10.txt) (LICENSE-APACHE, LICENSE-MIT) |
| is_terminal_polyfill | 1.70.2 | MIT OR Apache-2.0 | [is_terminal_polyfill-1.70.2.txt](licenses/rust/is_terminal_polyfill-1.70.2.txt) (LICENSE-APACHE, LICENSE-MIT) |
| itoa | 1.0.19 | MIT OR Apache-2.0 | [itoa-1.0.19.txt](licenses/rust/itoa-1.0.19.txt) (LICENSE-APACHE, LICENSE-MIT) |
| jobserver | 0.1.36 | MIT OR Apache-2.0 | [jobserver-0.1.36.txt](licenses/rust/jobserver-0.1.36.txt) (LICENSE-APACHE, LICENSE-MIT) |
| libc | 0.2.192 | MIT OR Apache-2.0 | [libc-0.2.192.txt](licenses/rust/libc-0.2.192.txt) (LICENSE-APACHE, LICENSE-MIT) |
| libm | 0.2.16 | MIT | [libm-0.2.16.txt](licenses/rust/libm-0.2.16.txt) (LICENSE.txt) |
| log | 0.4.35 | MIT OR Apache-2.0 | [log-0.4.35.txt](licenses/rust/log-0.4.35.txt) (LICENSE-APACHE, LICENSE-MIT) |
| memchr | 2.8.4 | Unlicense OR MIT | [memchr-2.8.4.txt](licenses/rust/memchr-2.8.4.txt) (COPYING, LICENSE-MIT, UNLICENSE) |
| memmap2 | 0.9.12 | MIT OR Apache-2.0 | [memmap2-0.9.12.txt](licenses/rust/memmap2-0.9.12.txt) (LICENSE-APACHE, LICENSE-MIT) |
| miniz_oxide | 0.8.9 | MIT OR Zlib OR Apache-2.0 | [miniz_oxide-0.8.9.txt](licenses/rust/miniz_oxide-0.8.9.txt) (LICENSE, LICENSE-APACHE.md, LICENSE-MIT.md, LICENSE-ZLIB.md) |
| miniz_oxide | 0.9.1 | MIT OR Zlib OR Apache-2.0 | [miniz_oxide-0.9.1.txt](licenses/rust/miniz_oxide-0.9.1.txt) (LICENSE, LICENSE-APACHE.md, LICENSE-MIT.md, LICENSE-ZLIB.md) |
| moxcms | 0.8.2 | BSD-3-Clause OR Apache-2.0 | [moxcms-0.8.2.txt](licenses/rust/moxcms-0.8.2.txt) (LICENSE-APACHE.md, LICENSE.md) |
| num-traits | 0.2.19 | MIT OR Apache-2.0 | [num-traits-0.2.19.txt](licenses/rust/num-traits-0.2.19.txt) (LICENSE-APACHE, LICENSE-MIT) |
| once_cell | 1.21.4 | MIT OR Apache-2.0 | [once_cell-1.21.4.txt](licenses/rust/once_cell-1.21.4.txt) (LICENSE-APACHE, LICENSE-MIT) |
| once_cell_polyfill | 1.70.2 | MIT OR Apache-2.0 | [once_cell_polyfill-1.70.2.txt](licenses/rust/once_cell_polyfill-1.70.2.txt) (LICENSE-APACHE, LICENSE-MIT) |
| percent-encoding | 2.3.2 | MIT OR Apache-2.0 | [percent-encoding-2.3.2.txt](licenses/rust/percent-encoding-2.3.2.txt) (LICENSE-APACHE, LICENSE-MIT) |
| pkg-config | 0.3.34 | MIT OR Apache-2.0 | [pkg-config-0.3.34.txt](licenses/rust/pkg-config-0.3.34.txt) (LICENSE-APACHE, LICENSE-MIT) |
| png | 0.18.1 | MIT OR Apache-2.0 | [png-0.18.1.txt](licenses/rust/png-0.18.1.txt) (LICENSE-APACHE, LICENSE-MIT) |
| proc-macro2 | 1.0.107 | MIT OR Apache-2.0 | [proc-macro2-1.0.107.txt](licenses/rust/proc-macro2-1.0.107.txt) (LICENSE-APACHE, LICENSE-MIT) |
| pxfm | 0.2.3 | BSD-3-Clause OR Apache-2.0 | [pxfm-0.2.3.txt](licenses/rust/pxfm-0.2.3.txt) (LICENSE-APACHE.md, LICENSE.md) |
| quote | 1.0.47 | MIT OR Apache-2.0 | [quote-1.0.47.txt](licenses/rust/quote-1.0.47.txt) (LICENSE-APACHE, LICENSE-MIT) |
| r-efi | 7.2.0 | MIT OR Apache-2.0 OR LGPL-2.1-or-later | [r-efi-7.2.0.txt](licenses/rust/r-efi-7.2.0.txt) (AUTHORS) |
| rayon | 1.12.0 | MIT OR Apache-2.0 | [rayon-1.12.0.txt](licenses/rust/rayon-1.12.0.txt) (LICENSE-APACHE, LICENSE-MIT) |
| rayon-core | 1.13.0 | MIT OR Apache-2.0 | [rayon-core-1.13.0.txt](licenses/rust/rayon-core-1.13.0.txt) (LICENSE-APACHE, LICENSE-MIT) |
| regex | 1.13.2 | MIT OR Apache-2.0 | [regex-1.13.2.txt](licenses/rust/regex-1.13.2.txt) (LICENSE-APACHE, LICENSE-MIT) |
| regex-automata | 0.4.19 | MIT OR Apache-2.0 | [regex-automata-0.4.19.txt](licenses/rust/regex-automata-0.4.19.txt) (LICENSE-APACHE, LICENSE-MIT) |
| regex-syntax | 0.8.12 | MIT OR Apache-2.0 | [regex-syntax-0.8.12.txt](licenses/rust/regex-syntax-0.8.12.txt) (LICENSE-APACHE, LICENSE-MIT, src/unicode_tables/LICENSE-UNICODE) |
| ring | 0.17.14 | Apache-2.0 AND ISC | [ring-0.17.14.txt](licenses/rust/ring-0.17.14.txt) (LICENSE, LICENSE-BoringSSL, LICENSE-other-bits, src/polyfill/once_cell/LICENSE-APACHE, src/polyfill/once_cell/LICENSE-MIT, third_party/fiat/LICENSE) |
| rustls | 0.23.49 | Apache-2.0 OR ISC OR MIT | [rustls-0.23.49.txt](licenses/rust/rustls-0.23.49.txt) (LICENSE-APACHE, LICENSE-ISC, LICENSE-MIT) |
| rustls-pki-types | 1.16.0 | MIT OR Apache-2.0 | [rustls-pki-types-1.16.0.txt](licenses/rust/rustls-pki-types-1.16.0.txt) (LICENSE-APACHE, LICENSE-MIT) |
| rustls-webpki | 0.103.17 | ISC | [rustls-webpki-0.103.17.txt](licenses/rust/rustls-webpki-0.103.17.txt) (LICENSE) |
| serde | 1.0.230 | MIT OR Apache-2.0 | [serde-1.0.230.txt](licenses/rust/serde-1.0.230.txt) (LICENSE-APACHE, LICENSE-MIT) |
| serde_core | 1.0.230 | MIT OR Apache-2.0 | [serde_core-1.0.230.txt](licenses/rust/serde_core-1.0.230.txt) (LICENSE-APACHE, LICENSE-MIT) |
| serde_derive | 1.0.230 | MIT OR Apache-2.0 | [serde_derive-1.0.230.txt](licenses/rust/serde_derive-1.0.230.txt) (LICENSE-APACHE, LICENSE-MIT) |
| serde_json | 1.0.157 | MIT OR Apache-2.0 | [serde_json-1.0.157.txt](licenses/rust/serde_json-1.0.157.txt) (LICENSE-APACHE, LICENSE-MIT) |
| sha2 | 0.10.9 | MIT OR Apache-2.0 | [sha2-0.10.9.txt](licenses/rust/sha2-0.10.9.txt) (LICENSE-APACHE, LICENSE-MIT) |
| shlex | 2.0.1 | MIT OR Apache-2.0 | [shlex-2.0.1.txt](licenses/rust/shlex-2.0.1.txt) (LICENSE-APACHE, LICENSE-MIT) |
| simd-adler32 | 0.3.10 | MIT | [simd-adler32-0.3.10.txt](licenses/rust/simd-adler32-0.3.10.txt) (LICENSE.md) |
| strsim | 0.11.1 | MIT | [strsim-0.11.1.txt](licenses/rust/strsim-0.11.1.txt) (LICENSE) |
| subtle | 2.6.1 | BSD-3-Clause | [subtle-2.6.1.txt](licenses/rust/subtle-2.6.1.txt) (LICENSE) |
| syn | 3.0.10 | MIT OR Apache-2.0 | [syn-3.0.10.txt](licenses/rust/syn-3.0.10.txt) (LICENSE-APACHE, LICENSE-MIT) |
| texpresso | 2.0.2 | MIT | [texpresso-2.0.2.txt](licenses/rust/texpresso-2.0.2.txt) (LICENSE) |
| thiserror | 2.0.24 | MIT OR Apache-2.0 | [thiserror-2.0.24.txt](licenses/rust/thiserror-2.0.24.txt) (LICENSE-APACHE, LICENSE-MIT) |
| thiserror-impl | 2.0.24 | MIT OR Apache-2.0 | [thiserror-impl-2.0.24.txt](licenses/rust/thiserror-impl-2.0.24.txt) (LICENSE-APACHE, LICENSE-MIT) |
| typenum | 1.20.1 | MIT OR Apache-2.0 | [typenum-1.20.1.txt](licenses/rust/typenum-1.20.1.txt) (LICENSE, LICENSE-APACHE, LICENSE-MIT) |
| unicode-ident | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 | [unicode-ident-1.0.27.txt](licenses/rust/unicode-ident-1.0.27.txt) (LICENSE-APACHE, LICENSE-MIT, LICENSE-UNICODE) |
| untrusted | 0.9.0 | ISC | [untrusted-0.9.0.txt](licenses/rust/untrusted-0.9.0.txt) (LICENSE.txt) |
| ureq | 3.6.0 | MIT OR Apache-2.0 | [ureq-3.6.0.txt](licenses/rust/ureq-3.6.0.txt) (LICENSE-APACHE, LICENSE-MIT) |
| ureq-proto | 0.7.2 | MIT OR Apache-2.0 | [ureq-proto-0.7.2.txt](licenses/rust/ureq-proto-0.7.2.txt) (LICENSE-APACHE.txt, LICENSE-MIT.txt) |
| utf8-zero | 0.8.1 | MIT OR Apache-2.0 | [utf8-zero-0.8.1.txt](licenses/rust/utf8-zero-0.8.1.txt) (LICENSE-APACHE, LICENSE-MIT) |
| utf8parse | 0.2.2 | Apache-2.0 OR MIT | [utf8parse-0.2.2.txt](licenses/rust/utf8parse-0.2.2.txt) (LICENSE-APACHE, LICENSE-MIT) |
| version_check | 0.9.5 | MIT/Apache-2.0 | [version_check-0.9.5.txt](licenses/rust/version_check-0.9.5.txt) (LICENSE-APACHE, LICENSE-MIT) |
| wasi | 0.11.1+wasi-snapshot-preview1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | [wasi-0.11.1_wasi-snapshot-preview1.txt](licenses/rust/wasi-0.11.1_wasi-snapshot-preview1.txt) (LICENSE-APACHE, LICENSE-Apache-2.0_WITH_LLVM-exception, LICENSE-MIT) |
| webpki-roots | 1.0.12 | CDLA-Permissive-2.0 | [webpki-roots-1.0.12.txt](licenses/rust/webpki-roots-1.0.12.txt) (LICENSE) |
| windows_aarch64_gnullvm | 0.52.6 | MIT OR Apache-2.0 | [windows_aarch64_gnullvm-0.52.6.txt](licenses/rust/windows_aarch64_gnullvm-0.52.6.txt) (license-apache-2.0, license-mit) |
| windows_aarch64_msvc | 0.52.6 | MIT OR Apache-2.0 | [windows_aarch64_msvc-0.52.6.txt](licenses/rust/windows_aarch64_msvc-0.52.6.txt) (license-apache-2.0, license-mit) |
| windows_i686_gnu | 0.52.6 | MIT OR Apache-2.0 | [windows_i686_gnu-0.52.6.txt](licenses/rust/windows_i686_gnu-0.52.6.txt) (license-apache-2.0, license-mit) |
| windows_i686_gnullvm | 0.52.6 | MIT OR Apache-2.0 | [windows_i686_gnullvm-0.52.6.txt](licenses/rust/windows_i686_gnullvm-0.52.6.txt) (license-apache-2.0, license-mit) |
| windows_i686_msvc | 0.52.6 | MIT OR Apache-2.0 | [windows_i686_msvc-0.52.6.txt](licenses/rust/windows_i686_msvc-0.52.6.txt) (license-apache-2.0, license-mit) |
| windows_x86_64_gnu | 0.52.6 | MIT OR Apache-2.0 | [windows_x86_64_gnu-0.52.6.txt](licenses/rust/windows_x86_64_gnu-0.52.6.txt) (license-apache-2.0, license-mit) |
| windows_x86_64_gnullvm | 0.52.6 | MIT OR Apache-2.0 | [windows_x86_64_gnullvm-0.52.6.txt](licenses/rust/windows_x86_64_gnullvm-0.52.6.txt) (license-apache-2.0, license-mit) |
| windows_x86_64_msvc | 0.52.6 | MIT OR Apache-2.0 | [windows_x86_64_msvc-0.52.6.txt](licenses/rust/windows_x86_64_msvc-0.52.6.txt) (license-apache-2.0, license-mit) |
| windows-link | 0.101.0 | MIT OR Apache-2.0 | [windows-link-0.101.0.txt](licenses/rust/windows-link-0.101.0.txt) (license-apache-2.0, license-mit) |
| windows-link | 0.2.1 | MIT OR Apache-2.0 | [windows-link-0.2.1.txt](licenses/rust/windows-link-0.2.1.txt) (license-apache-2.0, license-mit) |
| windows-sys | 0.101.0 | MIT OR Apache-2.0 | [windows-sys-0.101.0.txt](licenses/rust/windows-sys-0.101.0.txt) (license-apache-2.0, license-mit) |
| windows-sys | 0.52.0 | MIT OR Apache-2.0 | [windows-sys-0.52.0.txt](licenses/rust/windows-sys-0.52.0.txt) (license-apache-2.0, license-mit) |
| windows-sys | 0.61.2 | MIT OR Apache-2.0 | [windows-sys-0.61.2.txt](licenses/rust/windows-sys-0.61.2.txt) (license-apache-2.0, license-mit) |
| windows-targets | 0.52.6 | MIT OR Apache-2.0 | [windows-targets-0.52.6.txt](licenses/rust/windows-targets-0.52.6.txt) (license-apache-2.0, license-mit) |
| zeroize | 1.9.2 | Apache-2.0 OR MIT | [zeroize-1.9.2.txt](licenses/rust/zeroize-1.9.2.txt) (LICENSE-APACHE, LICENSE-MIT) |
| zlib-rs | 0.6.10 | Zlib | [zlib-rs-0.6.10.txt](licenses/rust/zlib-rs-0.6.10.txt) (LICENSE) |
| zmij | 1.0.23 | MIT | [zmij-1.0.23.txt](licenses/rust/zmij-1.0.23.txt) (LICENSE-MIT) |
