float color_brightness(float3 color) {
    // REC. 601 luminance coefficients for perceived brightness
    return dot(color, float3(0.30f, 0.59f, 0.11f));
}

float light_on_dark_contrast(float enhancedContrast, float3 color) {
    float brightness = color_brightness(color);
    float multiplier = saturate(4.0f * (0.75f - brightness));
    return enhancedContrast * multiplier;
}

float enhance_contrast(float alpha, float k) {
    return alpha * (k + 1.0f) / (alpha * k + 1.0f);
}

float apply_alpha_correction(float a, float b, float4 g) {
    float brightness_adjustment = g.x * b + g.y;
    float correction = brightness_adjustment * a + (g.z * b + g.w);
    return a + a * (1.0f - a) * correction;
}

float apply_contrast_and_gamma_correction(float sample, float3 color, float enhanced_contrast_factor, float4 gamma_ratios) {
    float enhanced_contrast = light_on_dark_contrast(enhanced_contrast_factor, color);
    float brightness = color_brightness(color);

    float contrasted = enhance_contrast(sample, enhanced_contrast);
    return apply_alpha_correction(contrasted, brightness, gamma_ratios);
}

// jade-rs: Skia の字の覆いの補正（SkMaskGamma.cpp の SkTMaskGamma_build_correcting_lut と SkColorSpaceLuminance）を、表を作らずに計算する。
//   gamma が 0 なら sRGB の変換（SkSRGBColorSpaceLuminance。chromium の Windows の既定 SK_GAMMA_SRGB）、1 なら線形、それ以外は冪。
float skia_to_luma(float gamma, float v) {
    if (gamma == 0.0f) {
        return v <= 0.04045f ? v / 12.92f : pow((v + 0.055f) / 1.055f, 2.4f);
    }
    return pow(v, gamma);
}

float skia_from_luma(float gamma, float v) {
    if (gamma == 0.0f) {
        return v <= 0.0031308f ? v * 12.92f : 1.055f * pow(v, 1.0f / 2.4f) - 0.055f;
    }
    return pow(v, 1.0f / gamma);
}

// a は DirectWrite のグレースケールの覆い、color は字の色（sRGB のまま）。返す値は、sRGB のまま混ぜるときの割合。
//   字の明るさは SkColorSpaceLuminance::computeLuminance と同じく、線形にして重みを付け、戻した 1 つの値
//   （Chromium の ClearType は色ごとに表を引くが、グレースケールの画には色ごとの覆いが無いので、明るさ 1 つで引く）。
//   Skia は明るさを 3 ビットに丸めた表を引くが、ここでは丸めない（色が少し違うだけで濃さが跳ぶのを避ける。差は、式を写したモデルの見積もりで 1% ほど）
float skia_mask_gamma(float a, float3 color, float contrast, float gamma) {
    float luma = dot(
        float3(skia_to_luma(gamma, color.r), skia_to_luma(gamma, color.g), skia_to_luma(gamma, color.b)),
        float3(0.2126f, 0.7152f, 0.0722f));
    float src = skia_from_luma(gamma, luma);
    // 地は字の反対の明るさと見なす（Skia の「Guess at the dst」）
    float dst = 1.0f - src;
    float lin_src = skia_to_luma(gamma, src);
    float lin_dst = skia_to_luma(gamma, dst);
    // コントラストは、字が白に近いほど 0 に近づける（adjustedContrast = contrast * linDst）
    float srca = a + (1.0f - a) * contrast * lin_dst * a;
    // 字と地がほとんど同じ明るさなら、混ぜ方を求められない（Skia と同じく、コントラストだけを掛ける）
    if (abs(src - dst) < 1.0f / 256.0f) {
        return srca;
    }
    float lin_out = lin_src * srca + (1.0f - srca) * lin_dst;
    return saturate((skia_from_luma(gamma, lin_out) - dst) / (src - dst));
}
