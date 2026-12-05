fn main() {
    #[cfg(windows)]
    {
        use std::env;
        use std::fs;
        use std::path::PathBuf;

        let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
        let ico_path = out_dir.join("savevault_icon.ico");

        let ico_bytes = generate_shield_ico();
        fs::write(&ico_path, ico_bytes).expect("Failed to write icon");

        let mut res = winres::WindowsResource::new();
        res.set_icon(ico_path.to_str().unwrap());
        res.compile().expect("Failed to compile Windows resources");
    }
}

#[cfg(windows)]
fn generate_shield_ico() -> Vec<u8> {
    let w: u32 = 32;
    let h: u32 = 32;
    let pixel_bytes = w * h * 4;
    let mask_bytes = (w / 8) * h;
    let dib_size = 40 + pixel_bytes + mask_bytes;

    let mut data = Vec::with_capacity((22 + dib_size) as usize);

    // ICONDIR (6 bytes)
    data.extend_from_slice(&0u16.to_le_bytes()); // Reserved
    data.extend_from_slice(&1u16.to_le_bytes()); // Type: 1 = ICO
    data.extend_from_slice(&1u16.to_le_bytes()); // Image count: 1

    // ICONDIRENTRY (16 bytes)
    data.push(w as u8);
    data.push(h as u8);
    data.push(0); // Color palette
    data.push(0); // Reserved
    data.extend_from_slice(&1u16.to_le_bytes()); // Color planes
    data.extend_from_slice(&32u16.to_le_bytes()); // Bits per pixel
    data.extend_from_slice(&dib_size.to_le_bytes()); // Bytes in resource
    data.extend_from_slice(&22u32.to_le_bytes()); // Offset to image data

    // BITMAPINFOHEADER (40 bytes)
    data.extend_from_slice(&40u32.to_le_bytes()); // Header size
    data.extend_from_slice(&(w as i32).to_le_bytes()); // Width
    data.extend_from_slice(&((h * 2) as i32).to_le_bytes()); // Height * 2 (XOR + AND)
    data.extend_from_slice(&1u16.to_le_bytes()); // Planes
    data.extend_from_slice(&32u16.to_le_bytes()); // BPP
    data.extend_from_slice(&0u32.to_le_bytes()); // Compression (BI_RGB)
    data.extend_from_slice(&pixel_bytes.to_le_bytes()); // Image size
    data.extend_from_slice(&0i32.to_le_bytes()); // X pixels/m
    data.extend_from_slice(&0i32.to_le_bytes()); // Y pixels/m
    data.extend_from_slice(&0u32.to_le_bytes()); // Colors used
    data.extend_from_slice(&0u32.to_le_bytes()); // Important colors

    // BGRA pixels (bottom-to-top)
    for y in (0..h).rev() {
        for x in 0..w {
            let (r, g, b, a) = shield_pixel(x, y);
            data.extend_from_slice(&[b, g, r, a]);
        }
    }

    // AND mask (all zeros since alpha channel is used)
    data.resize(data.len() + mask_bytes as usize, 0u8);
    data
}

#[cfg(windows)]
fn shield_pixel(x: u32, y: u32) -> (u8, u8, u8, u8) {
    let in_shield = if (3..=16).contains(&y) {
        (5..=26).contains(&x)
    } else if (17..=29).contains(&y) {
        let inset = ((y - 17) * 10) / 12;
        x >= 5 + inset && x <= 26 - inset
    } else {
        false
    };

    if !in_shield {
        return (0, 0, 0, 0);
    }

    let is_border = if (3..=4).contains(&y) {
        true
    } else if (5..=16).contains(&y) {
        x <= 6 || x >= 25
    } else {
        let inset = ((y - 17) * 10) / 12;
        x <= 6 + inset || x >= 25 - inset || y >= 28
    };

    if is_border {
        return (59, 130, 246, 255); // Синяя рамка
    }

    // Золотой замок / ядро в центре щита
    let is_emblem = ((13..=18).contains(&x) && (10..=14).contains(&y))
        || ((14..=17).contains(&x) && (15..=20).contains(&y));

    if is_emblem {
        return (250, 204, 21, 255);
    }

    (23, 37, 84, 255) // Тёмно-синий фон щита
}