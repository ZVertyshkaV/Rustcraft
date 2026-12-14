OpCapability Shader
OpMemoryModel Logical GLSL450
OpEntryPoint GLCompute %main "main"
OpExecutionMode %main LocalSize 1 1 1
%void = OpTypeVoid
%fn = OpTypeFunction %void
%f32 = OpTypeFloat 32
%v3 = OpTypeVector %f32 3
%c = OpConstant %f32 1
%cv = OpConstantComposite %v3 %c %c %c
%main = OpFunction %void None %fn
%l = OpLabel
%a = OpCompositeConstruct %v3 %c %c %c
%b = OpCompositeExtract %f32 %a 0
%d = OpCompositeInsert %v3 %c %a 1
%e = OpVectorExtractDynamic %f32 %a %c
OpReturn
OpFunctionEnd