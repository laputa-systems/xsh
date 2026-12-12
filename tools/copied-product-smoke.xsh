##! Checks copied distribution binaries and the packaged core archive in an
##! isolated temporary directory, with nothing else from the checkout. Run it
##! from the checkout root after `cargo dev dist` and `cargo dev release core`:
##!
##!     xsh tools/copied-product-smoke.xsh -- --bin-dir target/TRIPLE/dist \
##!       --core-archive dist/core-TAG.tar.xz --out REPORT.json [--linux [--linux-platform PLATFORM]]
##!
##! The archive must match `dist/core-TAG.sha256` and hold exactly what
##! `cargo dev release core` packages for this checkout. `--linux` runs the
##! commands in the pinned test image (`XSH_TEST_IMAGE` overrides it) on the
##! target's Docker platform. The checks are `release.copied_product_smoke`
##! in `dev/release.xsh`.
use context
use docker
use release

## Checks copied products and a packaged core archive, then writes a JSON report.
cli main(bin_dir: Path, core_archive: Path, out: Path, in_container = false, linux_platform = "") [fs, process, env, error, io] with {
  parameters: {
    bin_dir: {form: "--bin-dir DIR"},
    core_archive: {form: "--core-archive ARCHIVE"},
    out: {form: "--out REPORT"},
    in_container: {form: "--linux"},
  },
} {
  let ctx = context.create()?
  let platform = if linux_platform == "" { docker.platform(ctx)? } else { linux_platform }
  let image = if in_container { docker.image_name(ctx)? } else { "" }
  let options = release.CopiedSmokeOptions(
    bin_dir:,
    core_archive:,
    out:,
    linux: in_container,
    linux_platform: platform,
    image:,
  )
  let report = release.copied_product_smoke(ctx, options)?
  print f"passed {report.checks.len()} isolated checks; {report.core_scripts} packaged core scripts"
}
