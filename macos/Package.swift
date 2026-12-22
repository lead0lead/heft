// swift-tools-version:5.9
import PackageDescription

// Built by build.sh, which first puts libheft_core.a in build/lib.
let package = Package(
    name: "Heft",
    platforms: [.macOS(.v14)],
    dependencies: [
        .package(url: "https://github.com/sparkle-project/Sparkle", exact: "2.11.0"),
    ],
    targets: [
        .systemLibrary(name: "HeftCore"),
        .executableTarget(
            name: "Heft",
            dependencies: ["HeftCore", .product(name: "Sparkle", package: "Sparkle")],
            linkerSettings: [
                .unsafeFlags([
                    "-L\(Context.packageDirectory)/build/lib",
                    "-Xlinker", "-rpath", "-Xlinker", "@executable_path/../Frameworks",
                ]),
            ]),
    ])
