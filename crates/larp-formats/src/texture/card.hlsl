// card.hlsl - one subresource of a texture out of the console's tiled layout into linear rows, on the card: what
// `Layout::detile` (crate larp-formats, texture.rs) does on the CPU, one thread for each 32-bit word of the rows.
// `Pass` (texture/card.rs) fills the constants and holds the same function in Rust, which the tests compare with
// `Layout::detile` byte for byte; a change here is a change there.
//
// Written for both compilers `D3DCompile` may be (Microsoft's and, under Wine, vkd3d-shader's): structured word
// buffers at root descriptors, no byte address buffer methods.

cbuffer Constants : register(b0)
{
    uint src;           // bytes from `tiled`'s start to the level in the first slice read
    uint slice_bytes;   // bytes from one slice (array slice, depth slice, or slab of a thick layout) to the next
    uint dst;           // words from `rows`' start to the subresource's first row
    uint row_words;     // words from one row to the next
    uint slice_words;   // words from one depth slice to the next
    uint width;         // the level's size in elements (texels, or 4x4 blocks)
    uint height;
    uint element_log2;  // log2 of an element's bytes, 0 to 4
    uint is_tiled;      // 0: linear rows of `pitch` elements
    uint pitch;         // tiled: blocks in a row of blocks
    uint block_log2;    // log2 of a block's bytes
    uint block_logs;    // log2 of a block's width, height and depth in elements, a byte each
    uint tail_x;        // the level's place in the mip tail's block, in elements
    uint tail_y;
    uint x_bits;        // for each bit of a coordinate inside a block, the bit of the byte offset it becomes
    uint y_bits;        // (a nibble each, bit 0 first)
    uint z_bits;
};

StructuredBuffer<uint> tiled : register(t0);
RWStructuredBuffer<uint> rows : register(u0);

uint spread(uint c, uint bits)
{
    uint at = 0;
    for (uint i = 0; i < 8; i++)
    {
        at |= ((c >> i) & 1u) << ((bits >> (4u * i)) & 15u);
    }
    return at;
}

// The byte offset in `tiled` of element (x, y) of depth or array slice z.
uint element(uint x, uint y, uint z)
{
    uint3 logs = uint3(block_logs & 255u, (block_logs >> 8) & 255u, (block_logs >> 16) & 255u);
    uint base = src + (z >> logs.z) * slice_bytes;
    if (is_tiled == 0)
    {
        return base + ((y * pitch + x) << element_log2);
    }
    x += tail_x;
    y += tail_y;
    uint3 inside = uint3(x, y, z) & ((uint3(1u, 1u, 1u) << logs) - 1u);
    uint blocks = (y >> logs.y) * pitch + (x >> logs.x);
    return base + (blocks << block_log2) + (spread(inside.y, y_bits) | spread(inside.z, z_bits)) + spread(inside.x, x_bits);
}

[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID)
{
    if (id.y >= height)
    {
        return;
    }
    uint value = 0;
    if (element_log2 >= 2)
    {
        // An element is one word or several: this thread's word of its element.
        uint words_log2 = element_log2 - 2;
        uint e = id.x >> words_log2;
        if (e >= width)
        {
            return;
        }
        value = tiled[(element(e, id.y, id.z) >> 2) + (id.x & ((1u << words_log2) - 1u))];
    }
    else
    {
        // A word is four elements or two; past the row's end they are zeros.
        uint per = 4u >> element_log2;
        uint first = id.x * per;
        if (first >= width)
        {
            return;
        }
        uint bits = 8u << element_log2;
        uint mask = (1u << bits) - 1u;
        for (uint i = 0; i < 4; i++)
        {
            if (i < per && first + i < width)
            {
                uint at = element(first + i, id.y, id.z);
                value |= ((tiled[at >> 2] >> ((at & 3u) * 8u)) & mask) << (i * bits);
            }
        }
    }
    rows[dst + id.z * slice_words + id.y * row_words + id.x] = value;
}
