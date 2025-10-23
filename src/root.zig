const std = @import("std");

pub fn run() u8 {
    hello() catch |err| {
        std.log.err("{s}", .{@errorName(err)});
        return 1;
    };

    return 0;
}

pub fn hello() !void {
    try std.fs.File.stdout().writeAll("Hello, World!\n");
}

test "simple test" {
    var list = std.ArrayList(i32).init(std.testing.allocator);
    defer list.deinit();
    try list.append(42);
    try std.testing.expectEqual(@as(i32, 42), list.pop());
}
