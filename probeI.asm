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
%a = OpULessThan %bool %c1u %c1u
%b = OpUGreaterThanEqual %bool %c1u %c1u
%c = OpINotEqual %bool %c1i %c1i
%d = OpMatrixTimesVector %f32 %c1f %c1f
%e = OpVectorTimesScalar %f32 %c1f %c1f
%f = OpArrayLength %u32 %c1u 0
OpReturn
OpFunctionEnd