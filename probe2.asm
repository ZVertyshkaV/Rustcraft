OpCapability Shader
OpMemoryModel Logical GLSL450
OpEntryPoint GLCompute %main "main"
OpExecutionMode %main LocalSize 1 1 1
%void = OpTypeVoid
%fn = OpTypeFunction %void
%f32 = OpTypeFloat 32
%i32 = OpTypeInt 32 1
%u32 = OpTypeInt 32 0
%bool = OpTypeBool
%v3u = OpTypeVector %u32 3
%c1f = OpConstant %f32 1
%c1i = OpConstant %i32 1
%c1u = OpConstant %u32 1
%c0u = OpConstant %u32 0
%main = OpFunction %void None %fn
%l = OpLabel
%a = OpFAdd %f32 %c1f %c1f
%s = OpFSub %f32 %c1f %c1f
%m = OpFMul %f32 %c1f %c1f
%d = OpFDiv %f32 %c1f %c1f
%ia = OpIAdd %i32 %c1i %c1i
%is = OpISub %i32 %c1i %c1i
%im = OpIMul %i32 %c1i %c1i
%ie = OpIEqual %bool %c1i %c1i
%ine = OpINotEqual %bool %c1i %c1i
%ilt = OpSLessThan %bool %c1i %c1i
%igt = OpSGreaterThan %bool %c1i %c1i
%flt = OpFOrdLessThan %bool %c1f %c1f
%fgt = OpFOrdGreaterThan %bool %c1f %c1f
%stf = OpConvertSToF %f32 %c1i
%ftu = OpConvertFToU %u32 %c1f
%vts = OpVectorTimesScalar %f32 %c1f %c1f
%v3 = OpTypeVector %u32 3
%v = OpConstantComposite %v3u %c0u %c0u %c0u
%ext = OpCompositeExtract %u32 %v 0
OpReturn
OpFunctionEnd