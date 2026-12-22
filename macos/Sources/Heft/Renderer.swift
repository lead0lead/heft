import HeftCore
import Metal
import QuartzCore

/// Draws a frame's triangles, lines and text with Metal, over a clear
/// background so the window shows through around the disk. The shaders are
/// compiled when the app starts: they're tiny, macOS keeps the result, and
/// building heft needs no Metal toolchain.
final class Renderer {
    /// A piece of a text line on screen: corners in points, and in the
    /// atlas in pixels.
    struct Glyphs {
        var x: Float, y: Float, w: Float, h: Float
        var u: Float, v: Float, uw: Float, vh: Float
        var color: UInt32
    }

    private struct View {
        var size: SIMD2<Float>
        var scale: Float
        var atlas: Float
    }

    /// Room for one frame's data; there are three, so the CPU can fill one
    /// while the GPU still reads the others.
    private struct Slot {
        var vertices: MTLBuffer?
        var indices: MTLBuffer?
        var lines: MTLBuffer?
        var glyphs: MTLBuffer?
    }

    let device: MTLDevice
    private let queue: MTLCommandQueue
    private let fill: MTLRenderPipelineState
    private let line: MTLRenderPipelineState
    private let text: MTLRenderPipelineState
    private var smooth: MTLTexture?
    private var slots = [Slot](repeating: Slot(), count: 3)
    private var turn = 0
    private let free = DispatchSemaphore(value: 3)

    init?() {
        guard let device = MTLCreateSystemDefaultDevice(), let queue = device.makeCommandQueue(),
            let library = try? device.makeLibrary(source: shaders, options: nil)
        else { return nil }
        self.device = device
        self.queue = queue
        func pipeline(_ name: String) -> MTLRenderPipelineState? {
            let d = MTLRenderPipelineDescriptor()
            d.vertexFunction = library.makeFunction(name: name + "_vertex")
            d.fragmentFunction = library.makeFunction(name: name + "_fragment")
            d.rasterSampleCount = 4
            let c = d.colorAttachments[0]!
            c.pixelFormat = .bgra8Unorm
            c.isBlendingEnabled = true
            // The shaders multiply by alpha themselves.
            c.sourceRGBBlendFactor = .one
            c.sourceAlphaBlendFactor = .one
            c.destinationRGBBlendFactor = .oneMinusSourceAlpha
            c.destinationAlphaBlendFactor = .oneMinusSourceAlpha
            return try? device.makeRenderPipelineState(descriptor: d)
        }
        guard let fill = pipeline("fill"), let line = pipeline("line"), let text = pipeline("text")
        else { return nil }
        (self.fill, self.line, self.text) = (fill, line, text)
    }

    func draw(
        _ frame: HeftFrame, glyphs: [Glyphs], atlas: MTLTexture, on layer: CAMetalLayer, points: CGSize
    ) {
        guard let drawable = layer.nextDrawable(), let commands = queue.makeCommandBuffer() else { return }
        free.wait()
        turn = (turn + 1) % slots.count
        copy(frame.vertices, frame.vertex_count, to: &slots[turn].vertices)
        copy(frame.indices, frame.index_count, to: &slots[turn].indices)
        copy(frame.lines, frame.line_count, to: &slots[turn].lines)
        glyphs.withUnsafeBufferPointer {
            if let start = $0.baseAddress { copy(start, $0.count, to: &slots[turn].glyphs) }
        }
        let slot = slots[turn]

        let pass = MTLRenderPassDescriptor()
        let target = pass.colorAttachments[0]!
        target.texture = multisampled(like: drawable.texture)
        target.resolveTexture = drawable.texture
        target.loadAction = .clear
        target.clearColor = MTLClearColor(red: 0, green: 0, blue: 0, alpha: 0)
        target.storeAction = .multisampleResolve
        guard let encoder = commands.makeRenderCommandEncoder(descriptor: pass) else {
            free.signal()
            return
        }
        var view = View(
            size: [Float(points.width), Float(points.height)], scale: Float(layer.contentsScale),
            atlas: Float(atlas.width))
        encoder.setVertexBytes(&view, length: MemoryLayout<View>.stride, index: 1)
        encoder.setFragmentBytes(&view, length: MemoryLayout<View>.stride, index: 1)
        if frame.index_count > 0, let vertices = slot.vertices, let indices = slot.indices {
            encoder.setRenderPipelineState(fill)
            encoder.setVertexBuffer(vertices, offset: 0, index: 0)
            encoder.drawIndexedPrimitives(
                type: .triangle, indexCount: frame.index_count, indexType: .uint32, indexBuffer: indices,
                indexBufferOffset: 0)
        }
        if frame.line_count > 0, let lines = slot.lines {
            encoder.setRenderPipelineState(line)
            encoder.setVertexBuffer(lines, offset: 0, index: 0)
            encoder.drawPrimitives(
                type: .triangleStrip, vertexStart: 0, vertexCount: 4, instanceCount: frame.line_count)
        }
        if !glyphs.isEmpty, let buffer = slot.glyphs {
            encoder.setRenderPipelineState(text)
            encoder.setVertexBuffer(buffer, offset: 0, index: 0)
            encoder.setFragmentTexture(atlas, index: 0)
            encoder.drawPrimitives(
                type: .triangleStrip, vertexStart: 0, vertexCount: 4, instanceCount: glyphs.count)
        }
        encoder.endEncoding()
        commands.addCompletedHandler { [free] _ in free.signal() }
        if layer.presentsWithTransaction {
            commands.commit()
            commands.waitUntilScheduled()
            drawable.present()
        } else {
            commands.present(drawable)
            commands.commit()
        }
    }

    private func copy<T>(_ from: UnsafePointer<T>, _ count: Int, to buffer: inout MTLBuffer?) {
        let length = count * MemoryLayout<T>.stride
        guard length > 0 else { return }
        if (buffer?.length ?? 0) < length {
            buffer = device.makeBuffer(length: max(length * 3 / 2, 65536), options: .storageModeShared)
        }
        buffer?.contents().copyMemory(from: from, byteCount: length)
    }

    private func multisampled(like target: MTLTexture) -> MTLTexture? {
        if let smooth, smooth.width == target.width, smooth.height == target.height { return smooth }
        let d = MTLTextureDescriptor.texture2DDescriptor(
            pixelFormat: target.pixelFormat, width: target.width, height: target.height, mipmapped: false)
        d.textureType = .type2DMultisample
        d.sampleCount = 4
        d.usage = .renderTarget
        // On Apple's own GPUs the samples never leave the chip.
        d.storageMode = device.supportsFamily(.apple7) ? .memoryless : .private
        smooth = device.makeTexture(descriptor: d)
        return smooth
    }
}

private let shaders = """
    #include <metal_stdlib>
    using namespace metal;

    struct View { float2 size; float scale; float atlas; };
    struct Vertex { packed_float2 at; uint color; };
    struct Line { packed_float2 from; packed_float2 to; uint color; float width; };
    struct Glyphs { packed_float2 at; packed_float2 size; packed_float2 uv; packed_float2 uv_size; uint color; };

    static float4 place(float2 at, constant View &view) {
        float2 p = at / view.size * 2 - 1;
        return float4(p.x, -p.y, 0, 1);
    }

    static float4 premultiplied(uint color, float coverage) {
        float4 c = unpack_unorm4x8_to_float(color);
        c.a *= coverage;
        return float4(c.rgb * c.a, c.a);
    }

    struct Filled { float4 position [[position]]; float4 color; };

    vertex Filled fill_vertex(uint i [[vertex_id]], const device Vertex *vertices [[buffer(0)]],
                              constant View &view [[buffer(1)]]) {
        Vertex v = vertices[i];
        return { place(v.at, view), premultiplied(v.color, 1) };
    }

    fragment float4 fill_fragment(Filled in [[stage_in]]) { return in.color; }

    // Lines are rounded at both ends, so the pieces of a curve join up, and
    // fade out over the last pixel by their distance from the middle.
    struct Stroke {
        float4 position [[position]];
        float2 at;
        float length [[flat]];
        float half_width [[flat]];
        uint color [[flat]];
    };

    vertex Stroke line_vertex(uint corner [[vertex_id]], uint i [[instance_id]],
                              const device Line *lines [[buffer(0)]], constant View &view [[buffer(1)]]) {
        Line l = lines[i];
        float2 from = l.from, to = l.to;
        float2 along = to - from;
        float len = length(along);
        along = len > 0 ? along / len : float2(1, 0);
        float2 across = float2(-along.y, along.x);
        float reach = l.width / 2 + 1 / view.scale;
        float2 at = float2(corner & 1 ? len + reach : -reach, corner & 2 ? reach : -reach);
        return { place(from + along * at.x + across * at.y, view), at, len, l.width / 2, l.color };
    }

    fragment float4 line_fragment(Stroke in [[stage_in]], constant View &view [[buffer(1)]]) {
        float beyond = max(max(-in.at.x, in.at.x - in.length), 0.0);
        float distance = length(float2(beyond, in.at.y));
        return premultiplied(in.color, saturate((in.half_width - distance) * view.scale + 0.5));
    }

    struct Written { float4 position [[position]]; float2 uv; uint color [[flat]]; };

    vertex Written text_vertex(uint corner [[vertex_id]], uint i [[instance_id]],
                               const device Glyphs *glyphs [[buffer(0)]], constant View &view [[buffer(1)]]) {
        Glyphs g = glyphs[i];
        float2 k = float2(corner & 1, corner >> 1);
        return { place(float2(g.at) + k * float2(g.size), view),
                 (float2(g.uv) + k * float2(g.uv_size)) / view.atlas, g.color };
    }

    fragment float4 text_fragment(Written in [[stage_in]], texture2d<float> atlas [[texture(0)]]) {
        constexpr sampler linear(filter::linear);
        return premultiplied(in.color, atlas.sample(linear, in.uv).r);
    }
    """
