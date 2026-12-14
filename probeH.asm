OpCapability Shader
OpMemoryModel Logical GLSL450
OpEntryPoint GLCompute %main "main"
OpExecutionMode %main LocalSize 1 1 1
%glsl = OpExtInstImport "GLSL.std.450"
%void = OpTypeVoid
%fn = OpTypeFunction %void
%f32 = OpTypeFloat 32
%c1 = OpConstant %f32 1
%main = OpFunction %void None %fn
%l = OpLabel
%a = OpExtInst %f32 %glsl Pow %c1 %c1
%b = OpExtInst %f32 %glsl FMax %c1 %c1
%c = OpExtInst %f32 %glsl Floor %c1
%d = OpExtInst %f32 %glsl FAbs %c1
OpReturn
OpFunctionEnd