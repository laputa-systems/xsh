##! Print the major and minor number of a device node: `MAJOR MINOR`.
##!
##! `dd-block-fixture.sh` gives the loop device it attached to this script, then
##! makes `/dev/sda1` with the same numbers.

# A relative path reaches the kernel as written; the device is followed through
# a symlink, as `stat(2)` does.
cli main(device: Path) [fs, io, error] {
  let rdev = fs.stat(device, follow_symlinks: true)?.rdev
  print f"{fs.dev_major(rdev)} {fs.dev_minor(rdev)}"
}
