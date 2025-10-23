const std = @import("std");
const cw = @import("cw");

pub fn main() void {
    std.process.exit(cw.run());
}
