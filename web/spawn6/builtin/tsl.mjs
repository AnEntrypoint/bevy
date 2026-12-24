import { TSL } from "../draw/three.mjs";
import { note } from "../draw/compute.mjs";

export { color, vertexColor, sceneDepth, sceneDepthAt, viewportSharedTexture, depthFade, audioLevel, audioSpectrum, objectWorldMatrix, objectPosition, objectScale, objectDirection, materialColor, materialOpacity, materialEmissive, convertToTexture, texture } from "../draw/nodes.mjs";
export const instancedArray = (...given) => note(TSL.instancedArray(...given)), attributeArray = (...given) => note(TSL.attributeArray(...given));
export const atan2 = (y, x) => TSL.atan(y, x);
export const positionMorphed = TSL.positionLocal;
export const {
  uv, positionGeometry, positionLocal, positionWorld, positionView, positionViewDirection, positionWorldDirection, normalGeometry, normalLocal, normalView, normalWorld, normalWorldGeometry,
  normalViewGeometry, tangentLocal, tangentView, tangentWorld, bitangentView, bitangentWorld, cameraPosition, cameraViewMatrix, cameraWorldMatrix, cameraProjectionMatrix, cameraProjectionMatrixInverse, cameraNear,
  cameraFar, cameraNormalMatrix, screenUV, screenSize, screenCoordinate, screenDPR, viewport, viewportUV, viewportSize, viewportCoordinate, time, deltaTime,
  frameId, attribute, vertexIndex, instanceIndex, frontFacing, faceDirection, modelWorldMatrix, modelNormalMatrix, modelViewMatrix, modelWorldMatrixInverse, modelPosition, modelScale,
  modelDirection, modelViewPosition, modelRadius, billboarding, float, int, uint, bool, vec2, vec3, vec4, ivec2,
  ivec3, ivec4, uvec2, uvec3, uvec4, bvec2, bvec3, bvec4, mat2, mat3, mat4, mix,
  smoothstep, step, clamp, min, max, abs, floor, ceil, round, trunc, fract, sign,
  mod, negate, pow, pow2, pow3, pow4, sqrt, inverseSqrt, cbrt, exp, exp2, log,
  log2, sin, cos, tan, asin, acos, atan, sinh, cosh, tanh, length, lengthSq,
  distance, difference, dot, cross, normalize, reflect, refract, oneMinus, reciprocal, saturate, remap, remapClamp,
  degrees, radians, transformDirection, faceForward, determinant, transpose, inverse, any, all, dFdx, dFdy, fwidth,
  add, sub, mul, div, equal, notEqual, lessThan, greaterThan, lessThanEqual, greaterThanEqual, and, or,
  not, xor, bitAnd, bitOr, bitXor, bitNot, shiftLeft, shiftRight, floatBitsToInt, floatBitsToUint, intBitsToFloat, uintBitsToFloat,
  bitcast, mx_noise_float, mx_noise_vec3, mx_noise_vec4, mx_fractal_noise_float, mx_fractal_noise_vec2, mx_fractal_noise_vec3, mx_fractal_noise_vec4, mx_worley_noise_float, mx_worley_noise_vec2, mx_worley_noise_vec3, mx_cell_noise_float,
  mx_hsvtorgb, mx_rgbtohsv, mx_contrast, mx_ramplr, mx_ramptb, mx_splitlr, mx_splittb, mx_safepower, mx_aastep, triNoise3D, interleavedGradientNoise, hash,
  rand, range, oscSine, oscTriangle, oscSquare, oscSawtooth, Fn, If, Switch, Loop, Break, Continue,
  Return, Discard, select, varying, varyingProperty, vertexStage, property, Var, Const, uniform, uniformArray, array,
  struct, wgslFn, code, expression, buffer, storage, textureSize, textureLoad, textureLevel, textureBicubic, textureStore,
  texture3D, texture3DLevel, texture3DLoad, triplanarTexture, triplanarTextures, normalMap, bumpMap, parallaxUV, matcapUV, reflectVector, refractVector, rotate,
  rotateUV, spherizeUV, spritesheetUV, equirectUV, equirectDirection, luminance, saturation, vibrance, hue, grayscale, posterize, blendBurn,
  blendDodge, blendOverlay, blendScreen, blendColor, premultiplyAlpha, unpremultiplyAlpha, sRGBTransferEOTF, sRGBTransferOETF, linearDepth, viewZToPerspectiveDepth, viewZToOrthographicDepth, perspectiveDepthToViewZ,
  orthographicDepthToViewZ, packNormalToRGB, unpackRGBToNormal, directionToColor, colorToDirection, directionToFaceDirection, negateOnBackSide, checker, gain, pcurve, sinc, parabola,
  shapeCircle, V_GGX_SmithCorrelated, D_GGX, F_Schlick, BRDF_GGX, BRDF_Lambert, instance, compute, computeKernel, workgroupArray,
  workgroupBarrier, storageBarrier, textureBarrier, workgroupId, localId, invocationLocalIndex, invocationSubgroupIndex, numWorkgroups, subgroupSize, atomicAdd, atomicSub, atomicMax,
  atomicMin, atomicAnd, atomicOr, atomicXor, atomicStore, atomicLoad, PI, PI2, TWO_PI, HALF_PI, EPSILON, INFINITY,
  shadowPositionWorld, output, diffuseColor, roughness, metalness, emissive, nodeObject, overrideNode, sample,
} = TSL;
