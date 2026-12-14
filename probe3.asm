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
%c1f = OpConstant %f32 1
%c1i = OpConstant %i32 1
%c1u = OpConstant %u32 1
%main = OpFunction %void None %fn
%l = OpLabel
%a = OpConvertFToS %i32 %c1f
%b = OpConvertFToU %u32 %c1f
%c = OpConvertSToF %f32 %c1i
%d = OpConvertUToF %f32 %c1u
%e = OpBitcast %i32 %c1u
%f = OpSelect %i32 %c1i %c1i %c1i
%g = OpNot %i32 %c1i
%h = OpLogicalAnd %bool %c1u %c1u
OpReturn
OpFunctionEnd