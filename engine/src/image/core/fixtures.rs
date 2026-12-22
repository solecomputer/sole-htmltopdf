






use super::*;








pub(crate) fn png(
    width: u32,
    height: u32,
    depth: u8,
    colour_type: u8,
    interlace: u8,
    rows: &[u8],
) -> Vec<u8> {
    let mut out = PNG_SIGNATURE.to_vec();
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[depth, colour_type, 0, 0, interlace]);
    push_chunk(&mut out, *b"IHDR", &ihdr);
    push_chunk(&mut out, *b"IDAT", &zlib(rows));
    push_chunk(&mut out, *b"IEND", &[]);
    out
}
pub(crate) fn push_chunk(out: &mut Vec<u8>, tag: [u8; 4], data: &[u8]) {
    out.extend_from_slice(
        &u32::try_from(data.len())
            .expect("test data fits")
            .to_be_bytes(),
    );
    out.extend_from_slice(&tag);
    out.extend_from_slice(data);
    out.extend_from_slice(&crc32(tag, data).to_be_bytes());
}

pub(crate) fn zlib(raw: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    let mut at = 0;
    while at < raw.len() || raw.is_empty() && at == 0 {
        let take = (raw.len() - at).min(0xFFFF);
        let last = u8::from(at + take >= raw.len());
        out.push(last);
        out.extend_from_slice(&u16::try_from(take).expect("block fits").to_le_bytes());
        out.extend_from_slice(&(!u16::try_from(take).expect("block fits")).to_le_bytes());
        out.extend_from_slice(&raw[at..at + take]);
        at += take;
        if last == 1 {
            break;
        }
    }
    let (mut a, mut b) = (1_u32, 0_u32);
    for byte in raw {
        a = (a + u32::from(*byte)) % 65521;
        b = (b + a) % 65521;
    }
    out.extend_from_slice(&((b << 16) | a).to_be_bytes());
    out
}

pub(crate) fn rows(width: u32, height: u32, components: u32) -> Vec<u8> {
    let stride = usize::try_from(width * components + 1).expect("stride fits");
    vec![0_u8; stride * usize::try_from(height).expect("height fits")]
}






pub(crate) fn jpeg(
    sof: u8,
    precision: u8,
    width: u16,
    height: u16,
    components: u8,
    adobe: Option<u8>,
) -> Vec<u8> {
    jpeg_labelled(sof, precision, width, height, components, adobe, &[])
}







pub(crate) fn jpeg_labelled(
    sof: u8,
    precision: u8,
    width: u16,
    height: u16,
    components: u8,
    adobe: Option<u8>,
    ids: &[u8],
) -> Vec<u8> {
    let mut out = vec![0xFF, 0xD8];
    if let Some(transform) = adobe {
        let mut payload = b"Adobe".to_vec();
        payload.extend_from_slice(&[0, 100, 0, 0, 0, 0, transform]);
        out.extend_from_slice(&[0xFF, 0xEE]);
        out.extend_from_slice(
            &u16::try_from(payload.len() + 2)
                .expect("fits")
                .to_be_bytes(),
        );
        out.extend_from_slice(&payload);
    }
    let mut frame = vec![precision];
    frame.extend_from_slice(&height.to_be_bytes());
    frame.extend_from_slice(&width.to_be_bytes());
    frame.push(components);
    for id in 0..components {
        
        
        
        frame.extend_from_slice(&[ids.get(usize::from(id)).copied().unwrap_or(id + 1), 0x11, 0]);
    }
    out.extend_from_slice(&[0xFF, sof]);
    out.extend_from_slice(&u16::try_from(frame.len() + 2).expect("fits").to_be_bytes());
    out.extend_from_slice(&frame);
    
    
    out.extend_from_slice(&[0xFF, 0xDA, 0x00, 0x08, components, 1, 0, 0, 63, 0]);
    out.extend_from_slice(&[0x12, 0xFF, 0x00, 0x34, 0xFF, 0xD0, 0x56]);
    out.extend_from_slice(&[0xFF, 0xD9]);
    out
}
