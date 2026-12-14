OpCapability Shader
OpMemoryModel Logical GLSL450
OpEntryPoint GLCompute %main "main"
OpExecutionMode %main LocalSize 1 1 1
%void = OpTypeVoid
%fn = OpTypeFunction %void
%f32 = OpTypeFloat 32
%c1 = OpConstant %f32 1
%main = OpFunction %void None %fn
%l = OpLabel
%m = OpFMul %f32 %c1 %c1
OpReturn
OpFunctionEnd
