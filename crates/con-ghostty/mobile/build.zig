const std = @import("std");
pub fn build(b: *std.Build) void {
    // WASI enables the pinned VT module's Kitty and Wuffs features. The
    // browser supplies no WASI imports, filesystem, or native terminal IO.
    const target = b.resolveTargetQuery(.{ .cpu_arch = .wasm32, .os_tag = .wasi, .cpu_features_add = std.Target.wasm.featureSet(&.{.simd128}) });
    const dep = b.dependency("ghostty", .{ .target = target, .optimize = std.builtin.OptimizeMode.ReleaseSmall });
    const vt = dep.module("ghostty-vt-c");
    // Mount the unmodified sources alongside our entry point in Zig's
    // build cache. The upstream C entry point requires libc for stderr.
    const files = b.addWriteFiles();
    _ = files.addCopyDirectory(dep.path("src"), "src", .{});
    vt.root_source_file = files.addCopyFile(b.path("mobile.zig"), "src/con_mobile.zig");

    const exe = b.addExecutable(.{ .name = "ghostty-vt", .root_module = vt });
    exe.rdynamic = true;
    exe.entry = .disabled;
    exe.stack_size = 128 * 1024;
    b.installArtifact(exe);
}
